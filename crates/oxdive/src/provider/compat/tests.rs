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
                data: Vec::new(),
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
    // Drain the two announcement events (mode chunk + Listening), then
    // require an event produced by an actual completion round — an
    // Event::Error counts (transport works even if the model 404s).
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(90);
    let mut post_probe: Option<Event> = None;
    while std::time::Instant::now() < deadline && post_probe.is_none() {
        match tokio::time::timeout(std::time::Duration::from_secs(10), rx.recv()).await {
            Ok(Some(e @ (Event::ActionBatch(_) | Event::Done { .. } | Event::Error(_)))) => {
                post_probe = Some(e)
            }
            Ok(Some(_)) => {}
            Ok(None) => break,
            Err(_) => {}
        }
    }
    session.cancel().await.ok();
    match &post_probe {
        Some(Event::Error(e)) => eprintln!("live round errored (still a round-trip): {e}"),
        Some(e) => eprintln!("live round produced: {e:?}"),
        None => {}
    }
    assert!(
        post_probe.is_some(),
        "no completion-round event from live endpoint"
    );
}

/// Probe requests carry `tool_choice:"required"` — matcher helper.
fn probe_marker() -> wiremock::matchers::BodyContainsMatcher {
    wiremock::matchers::body_string_contains("\"tool_choice\":\"required\"")
}

#[tokio::test]
async fn sse_rejected_falls_back_to_non_streaming() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(probe_marker())
        .respond_with(ResponseTemplate::new(200).set_body_json(tool_call_response(
            json!({"actions": [{"action": "wait", "ms": 1}]}),
        )))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(wiremock::matchers::body_string_contains("\"stream\":true"))
        .respond_with(ResponseTemplate::new(400).set_body_string("stream unsupported"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(wiremock::matchers::body_string_contains("\"stream\":false"))
        .and(wiremock::matchers::body_string_contains(
            "\"text\":\"stream me\"",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(tool_call_response(
            json!({"actions": [{"action": "done", "summary": "fell back"}]}),
        )))
        .expect(1)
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
            text: "stream me".into(),
            observation: None,
            results: None,
        })
        .await
        .unwrap();
    let mut saw_done = false;
    for _ in 0..8 {
        if matches!(next_event(&mut rx).await, Event::Done { .. }) {
            saw_done = true;
            break;
        }
    }
    assert!(saw_done, "non-streaming fallback must complete the turn");
    server.verify().await;
}

#[tokio::test]
async fn extra_headers_applied_to_requests() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(header("x-tenant", "acme"))
        .respond_with(ResponseTemplate::new(200).set_body_json(tool_call_response(
            json!({"actions": [{"action": "done", "summary": "hdr ok"}]}),
        )))
        .expect(2) // probe + turn
        .mount(&server)
        .await;
    let mut extra = serde_json::Map::new();
    extra.insert("headers".into(), json!({"x-tenant": "acme"}));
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
    for _ in 0..6 {
        if matches!(next_event(&mut rx).await, Event::Done { .. }) {
            break;
        }
    }
    server.verify().await;
}

#[tokio::test]
async fn steer_closes_pending_calls_before_user_message() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(probe_marker())
        .respond_with(ResponseTemplate::new(200).set_body_json(tool_call_response(
            json!({"actions": [{"action": "wait", "ms": 1}]}),
        )))
        .mount(&server)
        .await;
    // The steered turn must carry a tool reply for the interrupted
    // call_1 before its user message — protocol validity. Mounted
    // before the turn-one mock: the steered request still carries the
    // original task in history, so the specific matcher must win by
    // registration order.
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(wiremock::matchers::body_string_contains(
            "\"tool_call_id\":\"call_1\"",
        ))
        .and(wiremock::matchers::body_string_contains(
            "superseded by steer",
        ))
        .and(wiremock::matchers::body_string_contains("new direction"))
        .respond_with(ResponseTemplate::new(200).set_body_json(tool_call_response(
            json!({"actions": [{"action": "done", "summary": "steered"}]}),
        )))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(wiremock::matchers::body_string_contains(
            "\"text\":\"turn one\"",
        ))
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
            text: "turn one".into(),
            observation: None,
            results: None,
        })
        .await
        .unwrap();
    // Wait for the batch (call_1 now pending), then steer mid-run.
    for _ in 0..8 {
        if matches!(next_event(&mut rx).await, Event::ActionBatch(_)) {
            break;
        }
    }
    session.steer("new direction".into()).await.unwrap();
    let mut saw_done = false;
    for _ in 0..8 {
        if matches!(next_event(&mut rx).await, Event::Done { .. }) {
            saw_done = true;
            break;
        }
    }
    assert!(saw_done);
    server.verify().await;
}

#[tokio::test]
async fn cancel_emits_status_done() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(probe_marker())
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
    session.cancel().await.unwrap();
    let mut saw = false;
    for _ in 0..6 {
        if matches!(
            next_event(&mut rx).await,
            Event::Status(oxdive_core::provider::SessionStatus::Done)
        ) {
            saw = true;
            break;
        }
    }
    assert!(saw, "cancel must emit Status(Done)");
}

/// JsonPrompt mode: unparseable action JSON → one corrective user
/// message → retry → success (spec AC4).
#[tokio::test]
async fn jsonprompt_corrective_retry_once() {
    let server = MockServer::start().await;
    // No probe mock → probe 404s → JsonPrompt mode. The corrective
    // mock mounts first — the retry's history still contains the task.
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(wiremock::matchers::body_string_contains(
            "not valid action JSON",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"message": {"role": "assistant",
                "content": "[{\"action\":\"done\",\"summary\":\"fixed\"}]"}}]
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(wiremock::matchers::body_string_contains(
            "\"text\":\"do it\"",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"message": {"role": "assistant",
                "content": "[1,2,3]"}}]
        })))
        .expect(1)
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
            text: "do it".into(),
            observation: None,
            results: None,
        })
        .await
        .unwrap();
    let mut saw_done = false;
    for _ in 0..8 {
        if matches!(next_event(&mut rx).await, Event::Done { .. }) {
            saw_done = true;
            break;
        }
    }
    assert!(saw_done, "corrective retry must recover the turn");
    server.verify().await;
}

/// JsonPrompt mode: corrective retry exhausted → Event::Error (AC4's
/// "malformed→retry→Error" tail).
#[tokio::test]
async fn jsonprompt_corrective_exhausted_errors() {
    let server = MockServer::start().await;
    // Probe 404s → JsonPrompt. EVERY completion returns garbage JSON —
    // turn fails, corrective appended, retry fails too → Error.
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(wiremock::matchers::body_string_contains(
            "\"text\":\"go bad\"",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"message": {"role": "assistant", "content": "[9,9]"}}]
        })))
        .expect(2) // initial + corrective retry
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
            text: "go bad".into(),
            observation: None,
            results: None,
        })
        .await
        .unwrap();
    let mut saw_err = false;
    for _ in 0..8 {
        if matches!(next_event(&mut rx).await, Event::Error(_)) {
            saw_err = true;
            break;
        }
    }
    assert!(saw_err, "exhausted corrective must surface Event::Error");
    server.verify().await;
}

// ---- WI-0007 S3 — guide-mode preamble ----

/// Drive one prompt and return every request body the mock saw.
async fn request_bodies_after_prompt(
    extra: serde_json::Map<String, serde_json::Value>,
) -> Vec<String> {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(tool_call_response(
            json!({"actions": [{"action": "done", "summary": "s"}]}),
        )))
        .mount(&server)
        .await;
    let provider = CompatProvider;
    let mut session = provider.start(cfg(&server, extra)).await.unwrap();
    let _rx = session.take_events().unwrap();
    session
        .prompt(oxdive_core::provider::Prompt {
            text: "guide me".into(),
            observation: None,
            results: None,
        })
        .await
        .unwrap();
    // Let the spawned round complete its request.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| String::from_utf8_lossy(&r.body).to_string())
        .collect()
}

#[tokio::test]
async fn guide_mode_appends_preamble_to_system_message() {
    let mut extra = serde_json::Map::new();
    extra.insert("mode".into(), json!("guide"));
    let bodies = request_bodies_after_prompt(extra).await;
    // The session prompt (not the probe) must carry the guide preamble.
    assert!(
        bodies.iter().skip(1).any(|b| b.contains("GUIDE MODE")),
        "expected guide preamble in a session request: {bodies:?}"
    );
    // The probe itself must NOT carry it.
    assert!(
        !bodies[0].contains("GUIDE MODE"),
        "probe leaked the session preamble"
    );
}

#[tokio::test]
async fn do_mode_omits_guide_preamble() {
    let bodies = request_bodies_after_prompt(Default::default()).await;
    assert!(
        !bodies.iter().any(|b| b.contains("GUIDE MODE")),
        "do-mode request carried the guide preamble"
    );
}

#[tokio::test]
async fn instructions_append_to_system_message() {
    let mut extra = serde_json::Map::new();
    extra.insert("instructions".into(), json!("always run cargo fmt"));
    let bodies = request_bodies_after_prompt(extra).await;
    assert!(
        bodies
            .iter()
            .skip(1)
            .any(|b| b.contains("## User instructions") && b.contains("always run cargo fmt")),
        "expected user-instructions section in a session request: {bodies:?}",
    );
}

#[tokio::test]
async fn invalid_mode_fails_closed() {
    let server = MockServer::start().await;
    let mut extra = serde_json::Map::new();
    extra.insert("mode".into(), json!("guided-typo"));
    let res = CompatProvider.start(cfg(&server, extra)).await;
    assert!(
        res.is_err(),
        "unparseable mode must error, not default to Do"
    );
    let err = res.err().unwrap();
    assert!(err.to_string().contains("unrecognized mode"), "{err}");
}

/// Loop-level e2e (WI-0030 contract 3): real CompatProvider HTTP → real
/// SessionLoop → real gate/executor — only the substrate is faked. Runs
/// ungated in `cargo test --workspace`; no display needed.
#[tokio::test]
async fn e2e_compat_wiremock_tool_calls_reaches_done() {
    let server = MockServer::start().await;
    // Probe (`tool_choice:"required"`) + real turn — same response shape;
    // the done action makes the loop terminate after executing.
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(tool_call_response(
            json!({"actions": [{"action": "wait", "ms": 1},
                              {"action": "done", "summary": "wiremock done"}]}),
        )))
        .expect(2)
        .mount(&server)
        .await;

    let session = CompatProvider
        .start(cfg(&server, Default::default()))
        .await
        .unwrap();
    let (ui, _uj) = crate::testkit::ScriptedUi::approving();
    let mut lp = crate::session::SessionLoop::new(
        oxdive_core::fake::FakeComputer::new(),
        oxdive_core::fake::FakeOverlay::new(),
        session,
        crate::session::SessionInput::none(),
        ui,
        false,
        oxdive_core::SessionMode::Do,
    )
    .expect("loop constructs on fake full caps");
    let status = lp
        .run("wait a millisecond then finish")
        .await
        .expect("session ran");
    assert_eq!(status, oxdive_core::provider::SessionStatus::Done);
    server.verify().await;
    // Done alone can't prove the mode — a JsonPrompt fallback also
    // terminates. Pin ToolCalls classification: the probe POST carried
    // `tool_choice:"required"` and a turn POST carried the tools array.
    let bodies: Vec<String> = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| String::from_utf8_lossy(&r.body).into_owned())
        .collect();
    assert!(
        bodies
            .iter()
            .any(|b| b.contains("\"tool_choice\":\"required\"")),
        "probe never asked tool_choice:required — {bodies:?}"
    );
    assert!(
        bodies.iter().any(|b| b.contains("\"tools\"")),
        "no request carried the tools array — {bodies:?}"
    );
}

// ─── WI-0017: resilient probe ladder ──────────────────────────────────

/// Sequential responder — wiremock has no built-in sequencing, so the
/// ladder's status-then-success scripts ride a shared cursor.
struct SeqResp(std::sync::Mutex<std::vec::IntoIter<ResponseTemplate>>);

impl SeqResp {
    fn of(responses: Vec<ResponseTemplate>) -> Self {
        Self(std::sync::Mutex::new(responses.into_iter()))
    }
}

impl wiremock::Respond for SeqResp {
    fn respond(&self, _req: &wiremock::Request) -> ResponseTemplate {
        self.0
            .lock()
            .unwrap()
            .next()
            .unwrap_or_else(|| ResponseTemplate::new(500).set_body_string("seq exhausted"))
    }
}

/// Pull the `mode: …` chunk text out of the session's event stream.
async fn mode_line(rx: &mut tokio::sync::mpsc::Receiver<Event>) -> String {
    for _ in 0..6 {
        if let Event::Chunk(t) = next_event(rx).await
            && t.starts_with("mode: ")
            && t != "mode: probing…"
        {
            return t;
        }
    }
    panic!("no mode: chunk in first events");
}

/// AC1 — 400 on `required` → fallback without the field → tools mode;
/// the fallback body carries NO `tool_choice` key.
#[tokio::test]
async fn probe_falls_back_without_tool_choice_on_400() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(probe_marker())
        .respond_with(ResponseTemplate::new(400).set_body_string("tool_choice not supported"))
        .expect(1)
        .mount(&server)
        .await;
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
    assert_eq!(mode_line(&mut rx).await, "mode: BatchedTools");
    let reqs = server.received_requests().await.unwrap();
    let fallback: serde_json::Value = serde_json::from_slice(&reqs[1].body).unwrap();
    assert!(
        fallback.get("tool_choice").is_none(),
        "fallback request leaked a tool_choice key: {fallback}"
    );
}

/// AC2 — 5xx transients retry with backoff; a probing… chunk precedes
/// the settled mode line.
#[tokio::test]
async fn probe_retries_transient_then_classifies() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(SeqResp::of(vec![
            ResponseTemplate::new(503),
            ResponseTemplate::new(503),
            ResponseTemplate::new(200).set_body_json(tool_call_response(
                json!({"actions": [{"action": "wait", "ms": 1}]}),
            )),
        ]))
        .mount(&server)
        .await;
    let provider = CompatProvider;
    let mut session = provider
        .start(cfg(&server, Default::default()))
        .await
        .unwrap();
    let mut rx = session.take_events().unwrap();
    let mut saw_probing = false;
    let mut mode = String::new();
    for _ in 0..6 {
        if let Event::Chunk(t) = next_event(&mut rx).await {
            if t == "mode: probing…" {
                saw_probing = true;
            } else if t.starts_with("mode: ") {
                mode = t;
                break;
            }
        }
    }
    assert_eq!(mode, "mode: BatchedTools");
    assert!(saw_probing, "probing… chunk missing before retries");
}

/// AC3 — persistent 5xx degrades with the unreachable reason.
#[tokio::test]
async fn probe_unreachable_after_retries_degrades() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    let provider = CompatProvider;
    let mut session = provider
        .start(cfg(&server, Default::default()))
        .await
        .unwrap();
    let mut rx = session.take_events().unwrap();
    assert_eq!(
        mode_line(&mut rx).await,
        "mode: JsonPrompt (probe unreachable after retries)"
    );
}

/// AC4 — prose answer settles JsonPrompt with the prose reason.
#[tokio::test]
async fn probe_prose_answer_degrades_with_reason() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{
                "message": {"role": "assistant", "content": "I can't call tools."},
                "finish_reason": "stop"
            }]
        })))
        .mount(&server)
        .await;
    let provider = CompatProvider;
    let mut session = provider
        .start(cfg(&server, Default::default()))
        .await
        .unwrap();
    let mut rx = session.take_events().unwrap();
    assert_eq!(
        mode_line(&mut rx).await,
        "mode: JsonPrompt (model answered in prose)"
    );
}

/// AC5 — pinned toolcalls emits zero probe requests.
#[tokio::test]
async fn pinned_tool_mode_skips_probe() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(tool_call_response(
            json!({"actions": [{"action": "done", "summary": "ok"}]}),
        )))
        .mount(&server)
        .await;
    let mut extra = serde_json::Map::new();
    extra.insert("tool_mode".into(), json!("toolcalls"));
    let provider = CompatProvider;
    let mut session = provider.start(cfg(&server, extra)).await.unwrap();
    let mut rx = session.take_events().unwrap();
    assert_eq!(mode_line(&mut rx).await, "mode: BatchedTools (pinned)");
    session
        .prompt(oxdive_core::provider::Prompt {
            text: "go".into(),
            observation: None,
            results: None,
        })
        .await
        .unwrap();
    for _ in 0..4 {
        if matches!(next_event(&mut rx).await, Event::Done { .. }) {
            break;
        }
    }
    let reqs = server.received_requests().await.unwrap();
    assert_eq!(
        reqs.len(),
        1,
        "pinned mode still probed — requests: {reqs:?}"
    );
    let body: serde_json::Value = serde_json::from_slice(&reqs[0].body).unwrap();
    assert!(
        body.get("tool_choice").is_none(),
        "pinned-mode turn must not send tool_choice: {body}"
    );
}

/// AC6 — an unrecognized tool_mode warns and falls back to auto (the
/// probe still runs).
#[tokio::test]
async fn bogus_tool_mode_falls_back_to_auto() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(tool_call_response(
            json!({"actions": [{"action": "wait", "ms": 1}]}),
        )))
        .mount(&server)
        .await;
    let mut extra = serde_json::Map::new();
    extra.insert("tool_mode".into(), json!("bogus"));
    let provider = CompatProvider;
    let mut session = provider.start(cfg(&server, extra)).await.unwrap();
    let mut rx = session.take_events().unwrap();
    assert_eq!(mode_line(&mut rx).await, "mode: BatchedTools");
    let reqs = server.received_requests().await.unwrap();
    let first: serde_json::Value = serde_json::from_slice(&reqs[0].body).unwrap();
    assert_eq!(
        first["tool_choice"], "required",
        "bogus tool_mode skipped the probe — {first}"
    );
}

/// AC5 — a warning-bearing Observation produces a `[warnings]` text
/// part in the user message (both modes ride `user_message`).
#[test]
fn user_message_carries_warnings_part() {
    let obs = oxdive_core::computer::Observation {
        frame: None,
        ax: None,
        displays: Vec::new(),
        warnings: vec!["capture failed: xcb protocol error".into()],
    };
    let msg = super::user_message("next", Some(&obs), false, &[]);
    let Some(super::wire::Content::Parts(parts)) = msg.content else {
        panic!("user message must be parts-array");
    };
    assert!(
        parts.iter().any(|p| matches!(
            p,
            super::wire::Part::Text { text } if text.starts_with("[warnings]\ncapture failed")
        )),
        "missing [warnings] part: {parts:?}"
    );
}

/// AC4 — pulled perception data becomes content parts: Image → image
/// part when vision, text note when not; Point → text part.
#[test]
fn user_message_carries_perception_data() {
    use super::wire::{Content, Part};
    use oxdive_core::computer::OutcomeData;
    let data = vec![
        OutcomeData::Image {
            data_url: "data:image/png;base64,AAAA".into(),
            width: 2,
            height: 2,
        },
        OutcomeData::Point { x: 42, y: 24 },
    ];
    // vision on → image part + cursor text
    let msg = super::user_message("next", None, true, &data);
    let Some(Content::Parts(parts)) = msg.content else {
        panic!("expected parts");
    };
    assert!(
        parts.iter().any(|p| matches!(p, Part::ImageUrl { .. })),
        "missing image part: {parts:?}"
    );
    assert!(parts.iter().any(|p| matches!(
        p,
        Part::Text { text } if text.contains("cursor-position")
    )));
    // vision off → image degrades to a text note, cursor still text
    let msg = super::user_message("next", None, false, &data);
    let Some(Content::Parts(parts)) = msg.content else {
        panic!("expected parts");
    };
    assert!(!parts.iter().any(|p| matches!(p, Part::ImageUrl { .. })));
    assert!(parts.iter().any(|p| matches!(
        p,
        Part::Text { text } if text.starts_with("[screenshot] captured")
    )));
}

/// AC2 — JsonPrompt mode's system message carries the action
/// enumeration (the tool schema is never sent in this mode).
#[tokio::test]
async fn jsonprompt_system_prompt_enumerates_actions() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"message": {"role": "assistant",
                "content": "[{\"action\":\"done\",\"summary\":\"ok\"}]"}}]
        })))
        .mount(&server)
        .await;
    let mut extra = serde_json::Map::new();
    extra.insert("tool_mode".into(), json!("jsonprompt"));
    let provider = CompatProvider;
    let mut session = provider.start(cfg(&server, extra)).await.unwrap();
    let mut rx = session.take_events().unwrap();
    assert_eq!(mode_line(&mut rx).await, "mode: JsonPrompt (pinned)");
    session
        .prompt(oxdive_core::provider::Prompt {
            text: "go".into(),
            observation: None,
            results: None,
        })
        .await
        .unwrap();
    for _ in 0..4 {
        if matches!(next_event(&mut rx).await, Event::Done { .. }) {
            break;
        }
    }
    let reqs = server.received_requests().await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&reqs[0].body).unwrap();
    let sys = body["messages"][0]["content"].as_str().unwrap_or_default();
    assert_eq!(body["messages"][0]["role"], "system");
    for needle in [
        "Valid actions:",
        "left_click{target}",
        "cursor_position",
        "done{summary?}",
    ] {
        assert!(sys.contains(needle), "system prompt missing `{needle}`");
    }
    // Bare done must also round-trip (AC3 wire side).
    assert!(sys.contains("[{\"action\":\"wait\",\"ms\":100}]"));
}
