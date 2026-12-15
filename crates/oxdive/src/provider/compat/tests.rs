//! Adapter-level tests over mock HTTP (wiremock) — spec criterion 3.

use oxdive_core::provider::{Event, Provider, SessionCfg};
use serde_json::json;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::CompatProvider;

fn cfg(server: &MockServer, extra: serde_json::Map<String, serde_json::Value>) -> SessionCfg {
    SessionCfg {
        provider_id: "openai-compat".into(),
        model: Some("test-model".into()),
        base_url: Some(format!("{}/v1", server.uri())),
        extra,
    }
}

fn tool_call_response(actions: serde_json::Value) -> serde_json::Value {
    json!({
        "choices": [{
            "message": {
                "role": "assistant",
                "content": null,
                "tool_calls": [{
                    "id": "call_1",
                    "type": "function",
                    "function": {"name": "computer", "arguments": actions.to_string()}
                }]
            },
            "finish_reason": "tool_calls"
        }]
    })
}

async fn next_event(rx: &mut tokio::sync::mpsc::Receiver<Event>) -> Event {
    tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
        .await
        .expect("timed out waiting for event")
        .expect("event channel closed")
}

#[tokio::test]
async fn probe_selects_batched_mode_on_valid_tool_call() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(tool_call_response(
            json!({"actions": [{"action": "wait", "ms": 1}]}),
        )))
        .mount(&server)
        .await;
    let provider = CompatProvider;
    let mut session = provider
        .start(cfg(&server, Default::default()))
        .await
        .unwrap();
    let mut rx = session.take_events().unwrap();
    session
        .prompt(oxdive_core::provider::Prompt {
            text: "do a thing".into(),
            observation: None,
            results: None,
        })
        .await
        .unwrap();
    // The prompt's response (same mock) yields an ActionBatch.
    let mut saw_batch = false;
    for _ in 0..4 {
        if let Event::ActionBatch(b) = next_event(&mut rx).await {
            assert_eq!(b.actions.len(), 1);
            saw_batch = true;
            break;
        }
    }
    assert!(saw_batch, "expected ActionBatch");
}

#[tokio::test]
async fn auth_header_from_api_key_env() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(header("authorization", "Bearer test-key-123"))
        .respond_with(ResponseTemplate::new(200).set_body_json(tool_call_response(
            json!({"actions": [{"action": "done", "summary": "ok"}]}),
        )))
        .expect(2)
        .mount(&server)
        .await;
    unsafe { std::env::set_var("OXDIVE_TEST_KEY", "test-key-123") };
    let mut extra = serde_json::Map::new();
    extra.insert("api_key_env".into(), json!("OXDIVE_TEST_KEY"));
    let provider = CompatProvider;
    let mut session = provider.start(cfg(&server, extra)).await.unwrap();
    let mut rx = session.take_events().unwrap();
    session
        .prompt(oxdive_core::provider::Prompt {
            text: "go".into(),
            observation: None,
            results: None,
        })
        .await
        .unwrap();
    // drain until Done
    for _ in 0..4 {
        if matches!(next_event(&mut rx).await, Event::Done { .. }) {
            break;
        }
    }
    server.verify().await;
}

#[tokio::test]
async fn results_become_tool_messages_echoing_call_id() {
    let server = MockServer::start().await;
    // Probe + first turn + results turn all get the tool-call response;
    // the results turn's request must contain role:tool with call_1.
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(tool_call_response(
            json!({"actions": [{"action": "wait", "ms": 1}]}),
        )))
        .mount(&server)
        .await;
    let provider = CompatProvider;
    let mut session = provider
        .start(cfg(&server, Default::default()))
        .await
        .unwrap();
    let mut rx = session.take_events().unwrap();
    session
        .prompt(oxdive_core::provider::Prompt {
            text: "x".into(),
            observation: None,
            results: None,
        })
        .await
        .unwrap();
    for _ in 0..4 {
        if matches!(next_event(&mut rx).await, Event::ActionBatch(_)) {
            break;
        }
    }
    session
        .prompt(oxdive_core::provider::Prompt {
            text: "next".into(),
            observation: None,
            results: Some(vec![oxdive_core::provider::TurnResult {
                call_id: "call_1".into(),
                ok: true,
                error: None,
                summary: "waited".into(),
            }]),
        })
        .await
        .unwrap();
    for _ in 0..4 {
        if matches!(next_event(&mut rx).await, Event::ActionBatch(_)) {
            break;
        }
    }
    // Inspect the received requests: the last one must carry the tool reply.
    let reqs = server.received_requests().await.unwrap();
    let last = reqs.last().unwrap();
    let body: serde_json::Value = serde_json::from_slice(&last.body).unwrap();
    let msgs = body["messages"].as_array().unwrap();
    assert!(
        msgs.iter().any(|m| m["role"] == "tool"
            && m["tool_call_id"] == "call_1"
            && m["content"] == "waited")
    );
}

#[tokio::test]
async fn json_prompt_mode_parses_array_from_content() {
    let server = MockServer::start().await;
    // Endpoint rejects tools-bearing requests → JsonPrompt mode;
    // then responds with a plain-content message carrying a JSON array.
    let arr = json!([{"action": "wait", "ms": 7}]).to_string();
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"message": {"role": "assistant", "content": arr}, "finish_reason": "stop"}]
        })))
        .mount(&server)
        .await;
    let provider = CompatProvider;
    let mut session = provider
        .start(cfg(&server, Default::default()))
        .await
        .unwrap();
    let mut rx = session.take_events().unwrap();
    session
        .prompt(oxdive_core::provider::Prompt {
            text: "x".into(),
            observation: None,
            results: None,
        })
        .await
        .unwrap();
    let mut saw = false;
    for _ in 0..6 {
        match next_event(&mut rx).await {
            Event::ActionBatch(b) => {
                assert!(matches!(
                    b.actions[0],
                    oxdive_core::action::Action::Wait { ms: 7 }
                ));
                saw = true;
                break;
            }
            _ => continue,
        }
    }
    assert!(saw, "expected ActionBatch from JSON content");
}

#[tokio::test]
async fn sse_streaming_assembles_batches() {
    let server = MockServer::start().await;
    // Probe (non-streaming) → batched mode.
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(wiremock::matchers::body_string_contains("\"stream\":false"))
        .respond_with(ResponseTemplate::new(200).set_body_json(tool_call_response(
            json!({"actions": [{"action": "wait", "ms": 1}]}),
        )))
        .mount(&server)
        .await;
    // Streaming turn → SSE frames, one tool_call split across deltas
    // (json! owns the escaping — no hand-rolled strings).
    let args_piece = r#"{"actions":[{"action":"wait","ms":"#;
    let f1 = json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name":"computer","arguments":args_piece}}]}}]}).to_string();
    let f2 =
        json!({"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"3}]}"}}]}}]})
            .to_string();
    let sse_body = format!("data: {f1}\n\ndata: {f2}\n\ndata: [DONE]\n\n");
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(wiremock::matchers::body_string_contains("\"stream\":true"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(sse_body.into_bytes(), "text/event-stream"),
        )
        .mount(&server)
        .await;
    let provider = CompatProvider;
    let mut session = provider
        .start(cfg(&server, Default::default()))
        .await
        .unwrap();
    let mut rx = session.take_events().unwrap();
    session
        .prompt(oxdive_core::provider::Prompt {
            text: "x".into(),
            observation: None,
            results: None,
        })
        .await
        .unwrap();
    let mut saw = false;
    for _ in 0..6 {
        if let Event::ActionBatch(b) = next_event(&mut rx).await {
            assert!(matches!(
                b.actions[0],
                oxdive_core::action::Action::Wait { ms: 3 }
            ));
            saw = true;
            break;
        }
    }
    assert!(saw, "expected ActionBatch assembled from SSE deltas");
}

/// Live smoke test against a real Ollama — spec criterion 8.
/// `cargo test -p oxdive -- --ignored live_ollama` with
/// `OXDIVE_LIVE_OLLAMA=1` (optional `OXDIVE_OLLAMA_MODEL`,
/// `OXDIVE_OLLAMA_URL`). Non-hermetic by design; asserts only that the
/// session round-trips without transport errors.
#[tokio::test]
#[ignore = "requires a live OpenAI-compatible endpoint"]
async fn live_ollama_smoke() {
    if std::env::var("OXDIVE_LIVE_OLLAMA").ok().as_deref() != Some("1") {
        eprintln!("skipping: set OXDIVE_LIVE_OLLAMA=1 to run");
        return;
    }
    let base =
        std::env::var("OXDIVE_OLLAMA_URL").unwrap_or_else(|_| "http://localhost:11434/v1".into());
    let model = std::env::var("OXDIVE_OLLAMA_MODEL").unwrap_or_else(|_| "qwen3:4b".into());
    let provider = CompatProvider;
    let mut session = provider
        .start(oxdive_core::provider::SessionCfg {
            provider_id: "openai-compat".into(),
            model: Some(model),
            base_url: Some(base),
            extra: Default::default(),
        })
        .await
        .expect("start");
    let mut rx = session.take_events().expect("events");
    session
        .prompt(oxdive_core::provider::Prompt {
            text: "Reply with the single word: ready".into(),
            observation: None,
            results: None,
        })
        .await
        .expect("prompt");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let mut got = Vec::new();
    while std::time::Instant::now() < deadline && got.is_empty() {
        if let Ok(Some(e)) =
            tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv()).await
        {
            got.push(e);
        }
    }
    session.cancel().await.ok();
    assert!(!got.is_empty(), "no events from live endpoint");
}
