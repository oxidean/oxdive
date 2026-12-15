//! GUI-model adapter — UI-TARS-2/OpenCUA over OpenAI-compatible chat.
//!
//! The model sees a resized screenshot per turn and emits
//! `Thought:`/`Action:` text — the action DSL is parsed by `dsl.rs`
//! into an `ActionBatch`. No tool surface at all
//! (`context/decisions/gui-model-session-shape.md`,
//! `gui-model-dsl-coord-space.md`).

pub mod dsl;

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use oxdive_core::action::ActionBatch;
use oxdive_core::computer::{Frame, FrameFormat, Observation};
use oxdive_core::provider::{Event, Prompt, Provider, Session, SessionCfg};
use oxdive_core::{Error, Result};
use tokio::sync::mpsc;

use crate::provider::compat::wire::{ChatMessage, Part};

/// doubao system prompt — pinned from bytedance/UI-TARS `prompt.py`.
const SYSTEM_TMPL: &str = r#"You are a GUI agent. You are given a task and your action history, with screenshots. You need to perform the next action to complete the task.

## Output Format
```
Thought: ...
Action: ...
```

## Action Space

click(point='<point>x1 y1</point>')
left_double(point='<point>x1 y1</point>')
right_double(point='<point>x1 y1</point>')
drag(start_point='<point>x1 y1</point>', end_point='<point>x2 y2</point>')
hotkey(key='ctrl c') # Split keys with a space and use lowercase. Also, do not use more than 3 keys in one hotkey action.
type(content='xxx') # Use escape characters \\', \\", and \\n in content part to ensure we can parse the content in normal python string format. If you want to submit your input, use \\n at the end of content.
scroll(point='<point>x1 y1</point>', direction='down or up or right or left') # Show more information on the `direction` side.
wait() #Sleep for 5s and take a screenshot to check for any changes.
finished(content='xxx') # Use escape characters \\', \\", and \\n in content part to ensure we can parse the content in normal python string format.

## Note
- Use English in `Thought` part.
- Write a small plan and finally summarize your next action (with its target element) in one sentence in `Thought` part.

## User Instruction
{instruction}
"#;

struct GuiModelCfg {
    model: String,
    base_url: String,
    api_key_env: Option<String>,
    max_steps: u32,
    image_max_w: u32,
}

impl GuiModelCfg {
    fn from(cfg: &SessionCfg) -> Self {
        let ex = &cfg.extra;
        let num = |k: &str, d: u32| {
            ex.get(k)
                .and_then(|v| v.as_u64())
                .map(|v| v as u32)
                .unwrap_or(d)
        };
        Self {
            model: cfg.model.clone().unwrap_or_else(|| "ui-tars-1.5-7b".into()),
            base_url: cfg
                .base_url
                .clone()
                .unwrap_or_else(|| "http://localhost:8000/v1".into()),
            api_key_env: ex
                .get("gui_model.api_key_env")
                .and_then(|v| v.as_str())
                .map(String::from),
            max_steps: num("gui_model.max_steps", 50),
            image_max_w: num("gui_model.image_max_w", 1000),
        }
    }
}

struct Shared {
    messages: Vec<ChatMessage>,
    task: String,
    steps: u32,
    cancelled: bool,
    retry_used: bool,
    /// (op-signature) repeat guard — last action's name+coords.
    last_sig: Option<String>,
    repeats: u32,
    in_flight: bool,
}

/// Live gui-model session — one model turn per `prompt()` call, same
/// cadence the SessionLoop drives compat turns.
pub struct GuiModelSession {
    shared: Arc<Mutex<Shared>>,
    http: reqwest::Client,
    cfg: Arc<GuiModelCfg>,
    tx: mpsc::Sender<Event>,
    rx: Mutex<Option<mpsc::Receiver<Event>>>,
}

pub struct GuiModelProvider;

#[async_trait]
impl Provider for GuiModelProvider {
    async fn start(&self, cfg: SessionCfg) -> Result<Box<dyn Session>> {
        let (tx, rx) = mpsc::channel(256);
        Ok(Box::new(GuiModelSession {
            shared: Arc::new(Mutex::new(Shared {
                messages: Vec::new(),
                task: String::new(),
                steps: 0,
                cancelled: false,
                retry_used: false,
                last_sig: None,
                repeats: 0,
                in_flight: false,
            })),
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(120))
                .build()
                .map_err(|e| Error::Other(e.into()))?,
            cfg: Arc::new(GuiModelCfg::from(&cfg)),
            tx,
            rx: Mutex::new(Some(rx)),
        }))
    }
}

/// Resize frame to `image_max_w` (aspect kept) → (data-url, sent_w).
/// Model space == sent-image space — the coord scale follows.
fn frame_part(f: &Frame, max_w: u32) -> Option<(String, u32)> {
    use base64::Engine;
    let img = match f.format {
        FrameFormat::Png => image::load_from_memory(&f.data).ok()?.to_rgba8(),
        FrameFormat::Rgba => image::RgbaImage::from_raw(f.width, f.height, f.data.to_vec())?,
    };
    let w = img.width();
    let img = if w > max_w {
        image::DynamicImage::ImageRgba8(img)
            .resize(max_w, u32::MAX, image::imageops::FilterType::Triangle)
            .to_rgba8()
    } else {
        img
    };
    let sent_w = img.width();
    let mut buf = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut buf, image::ImageFormat::Png)
        .ok()?;
    Some((
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(buf.into_inner())
        ),
        sent_w,
    ))
}

fn display_w(obs: &Observation) -> u32 {
    obs.displays.first().map(|d| d.bounds.w).unwrap_or(0)
}

/// Build the per-turn user message: steer/results text + frame part.
fn user_turn(p: &Prompt, cfg: &GuiModelCfg) -> (ChatMessage, f64) {
    let mut parts = Vec::new();
    let mut text = String::new();
    if let Some(rs) = &p.results {
        for r in rs {
            text.push_str(&format!(
                "step result {}: {} — {}\n",
                r.call_id,
                if r.ok { "ok" } else { "failed" },
                r.summary
            ));
        }
    }
    if !p.text.is_empty() {
        text.push_str(&format!("user steers: {}\n", p.text));
    }
    let mut scale = 1.0;
    if let Some(o) = &p.observation {
        if let Some(f) = &o.frame {
            if let Some((url, sent_w)) = frame_part(f, cfg.image_max_w) {
                scale = dsl::scale_for(sent_w, display_w(o).max(sent_w));
                parts.push(Part::image(url));
            }
        }
    }
    if !text.is_empty() {
        parts.insert(0, Part::text(text.trim_end().to_string()));
    }
    if parts.is_empty() {
        parts.push(Part::text("(no change)".into()));
    }
    (ChatMessage::user_parts(parts), scale)
}

async fn emit(tx: &mpsc::Sender<Event>, ev: Event) {
    let _ = tx.send(ev).await;
}

/// POST one turn; returns the assistant text.
async fn post_turn(
    http: &reqwest::Client,
    cfg: &GuiModelCfg,
    messages: &[ChatMessage],
) -> Result<String> {
    let mut r = http
        .post(format!("{}/chat/completions", cfg.base_url))
        .json(&serde_json::json!({"model": cfg.model, "messages": messages}));
    if let Some(env) = &cfg.api_key_env {
        let key = std::env::var(env).map_err(|_| Error::Provider(format!("{env} unset")))?;
        r = r.bearer_auth(key);
    }
    let resp = r.send().await.map_err(|e| Error::Provider(e.to_string()))?;
    let status = resp.status();
    let v: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| Error::Provider(e.to_string()))?;
    if !status.is_success() {
        return Err(Error::Provider(format!(
            "gui-model HTTP {status}: {}",
            &v.to_string()[..v.to_string().len().min(300)]
        )));
    }
    v.pointer("/choices/0/message/content")
        .and_then(|c| c.as_str())
        .map(String::from)
        .ok_or_else(|| Error::Provider("empty choices".into()))
}

/// One model turn — POST, parse, emit events. Runs inside a spawned
/// task so `prompt()` returns immediately.
async fn turn(
    shared: Arc<Mutex<Shared>>,
    http: reqwest::Client,
    cfg: Arc<GuiModelCfg>,
    tx: mpsc::Sender<Event>,
    scale: f64,
) {
    for attempt in 0..2 {
        let msgs = shared.lock().unwrap().messages.clone();
        let text = match post_turn(&http, &cfg, &msgs).await {
            Ok(t) => t,
            Err(e) => {
                emit(&tx, Event::Error(e.to_string())).await;
                break;
            }
        };
        shared.lock().unwrap().messages.push(ChatMessage {
            role: "assistant".into(),
            content: Some(crate::provider::compat::wire::Content::Text(text.clone())),
            tool_calls: None,
            tool_call_id: None,
            name: None,
        });
        match dsl::parse(&text, scale) {
            Ok(parsed) => {
                if let Some(t) = &parsed.thought {
                    emit(&tx, Event::Chunk(t.clone())).await;
                }
                if let Some(d) = parsed.done {
                    emit(&tx, Event::Done { summary: d }).await;
                    break;
                }
                if parsed.call_user {
                    emit(&tx, Event::Chunk("🙋 agent asks for your help".into())).await;
                    emit(
                        &tx,
                        Event::Status(oxdive_core::provider::SessionStatus::Paused),
                    )
                    .await;
                    break;
                }
                // repeat guard — same action signature 3× → Done
                let sig = parsed
                    .actions
                    .first()
                    .map(|a| format!("{a:?}").chars().take(80).collect::<String>())
                    .unwrap_or_default();
                let stuck = {
                    let mut s = shared.lock().unwrap();
                    if s.last_sig.as_deref() == Some(&sig) {
                        s.repeats += 1;
                    } else {
                        s.repeats = 0;
                        s.last_sig = Some(sig);
                    }
                    if s.repeats >= 2 {
                        s.in_flight = false;
                        true
                    } else {
                        false
                    }
                };
                if stuck {
                    emit(
                        &tx,
                        Event::Done {
                            summary: "stuck repeating action".into(),
                        },
                    )
                    .await;
                    return;
                }
                emit(
                    &tx,
                    Event::ActionBatch(ActionBatch {
                        schema_version: oxdive_core::action::SCHEMA_VERSION,
                        actions: parsed.actions,
                    }),
                )
                .await;
                break;
            }
            Err(e) if attempt == 0 => {
                shared.lock().unwrap().retry_used = true;
                shared
                    .lock()
                    .unwrap()
                    .messages
                    .push(ChatMessage::user(format!(
                        "invalid output ({e}) — output exactly `Thought:` then `Action: op(...)`"
                    )));
                continue;
            }
            Err(e) => {
                emit(&tx, Event::Error(format!("unparseable action: {e}"))).await;
                break;
            }
        }
    }
    shared.lock().unwrap().in_flight = false;
}

#[async_trait]
impl Session for GuiModelSession {
    async fn prompt(&self, p: Prompt) -> Result<()> {
        let (msg, scale) = user_turn(&p, &self.cfg);
        {
            let mut s = self.shared.lock().unwrap();
            if s.cancelled {
                return Err(Error::Provider("session cancelled".into()));
            }
            if s.messages.is_empty() {
                // first turn — seed system template + task
                s.task = p.text.clone();
                s.messages.push(ChatMessage::system(
                    SYSTEM_TMPL.replace("{instruction}", &p.text),
                ));
            }
            s.steps += 1;
            if s.steps > self.cfg.max_steps {
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    emit(
                        &tx,
                        Event::Done {
                            summary: "step cap reached".into(),
                        },
                    )
                    .await;
                });
                return Ok(());
            }
            s.messages.push(msg);
            if s.in_flight {
                // a turn is already POSTing — the new message lands in
                // history and is picked up by the next prompt call.
                return Ok(());
            }
            s.in_flight = true;
        }
        tokio::spawn(turn(
            self.shared.clone(),
            self.http.clone(),
            self.cfg.clone(),
            self.tx.clone(),
            scale,
        ));
        Ok(())
    }

    async fn steer(&self, text: String) -> Result<()> {
        self.shared
            .lock()
            .unwrap()
            .messages
            .push(ChatMessage::user(format!("user steers: {text}")));
        Ok(())
    }

    async fn cancel(&self) -> Result<()> {
        let mut s = self.shared.lock().unwrap();
        s.cancelled = true;
        let tx = self.tx.clone();
        tokio::spawn(async move {
            emit(
                &tx,
                Event::Status(oxdive_core::provider::SessionStatus::Done),
            )
            .await;
            emit(
                &tx,
                Event::Done {
                    summary: "cancelled".into(),
                },
            )
            .await;
        });
        Ok(())
    }

    fn take_events(&mut self) -> Option<mpsc::Receiver<Event>> {
        self.rx.lock().unwrap().take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxdive_core::action::Action;
    use oxdive_core::action::Rect;
    use oxdive_core::computer::{DisplayInfo, Frame, FrameFormat, Observation};
    use oxdive_core::provider::TurnResult;
    use wiremock::matchers::method;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn cfg(url: &str) -> SessionCfg {
        SessionCfg {
            provider_id: "gui-model".into(),
            model: Some("m".into()),
            base_url: Some(url.into()),
            extra: Default::default(),
        }
    }

    fn obs() -> Observation {
        Observation {
            frame: Some(Frame {
                display_id: 0,
                width: 100,
                height: 100,
                format: FrameFormat::Rgba,
                data: bytes::Bytes::from(vec![0u8; 100 * 100 * 4]),
            }),
            ax: None,
            displays: vec![DisplayInfo {
                id: 0,
                bounds: Rect {
                    x: 0,
                    y: 0,
                    w: 1000,
                    h: 800,
                },
                scale: 1.0,
                primary: true,
            }],
        }
    }

    async fn reply(server: &MockServer, body: serde_json::Value) {
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(server)
            .await;
    }

    fn msg(content: &str) -> serde_json::Value {
        serde_json::json!({"choices":[{"message":{"content":content}}]})
    }

    async fn next_ev(rx: &mut mpsc::Receiver<Event>) -> Event {
        tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
            .await
            .expect("event timeout")
            .expect("channel closed")
    }

    #[tokio::test]
    async fn turn_emits_chunk_and_batch() {
        let server = MockServer::start().await;
        reply(
            &server,
            msg("Thought: open menu
Action: click(point='<point>50 40</point>')"),
        )
        .await;
        let p = GuiModelProvider;
        let mut s = p.start(cfg(&format!("{}/v1", server.uri()))).await.unwrap();
        let mut rx = s.take_events().unwrap();
        s.prompt(Prompt {
            text: "do it".into(),
            observation: Some(obs()),
            results: None,
        })
        .await
        .unwrap();
        let mut got_batch = None;
        let mut got_chunk = None;
        for _ in 0..2 {
            match next_ev(&mut rx).await {
                Event::Chunk(c) => got_chunk = Some(c),
                Event::ActionBatch(b) => got_batch = Some(b),
                _ => {}
            }
        }
        assert_eq!(got_chunk.as_deref(), Some("open menu"));
        let b = got_batch.unwrap();
        match &b.actions[0] {
            Action::LeftClick(pa) => match pa.target {
                // sent image: 100w frame (already < max_w) → scale 10
                oxdive_core::action::Target::Point { x, y, .. } => {
                    assert_eq!((x, y), (500, 400))
                }
                _ => panic!("not a point"),
            },
            a => panic!("{a:?}"),
        }
        // request carried an image part
        let reqs = server.received_requests().await.unwrap();
        let body = String::from_utf8_lossy(&reqs[0].body);
        assert!(body.contains("image_url"), "no image part: {body}");
    }

    #[tokio::test]
    async fn finished_and_calluser_map_terminal_events() {
        let server = MockServer::start().await;
        reply(&server, msg("Action: finished(content='task complete')")).await;
        let p = GuiModelProvider;
        let mut s = p.start(cfg(&format!("{}/v1", server.uri()))).await.unwrap();
        let mut rx = s.take_events().unwrap();
        s.prompt(Prompt {
            text: "t".into(),
            observation: Some(obs()),
            results: None,
        })
        .await
        .unwrap();
        match next_ev(&mut rx).await {
            Event::Done { summary } => assert_eq!(summary, "task complete"),
            e => panic!("{e:?}"),
        }

        // call_user path — separate session, same server now returns call_user
        let server2 = MockServer::start().await;
        reply(&server2, msg("Action: call_user()")).await;
        let mut s2 = p
            .start(cfg(&format!("{}/v1", server2.uri())))
            .await
            .unwrap();
        let mut rx2 = s2.take_events().unwrap();
        s2.prompt(Prompt {
            text: "t".into(),
            observation: Some(obs()),
            results: None,
        })
        .await
        .unwrap();
        let mut paused = false;
        for _ in 0..2 {
            match next_ev(&mut rx2).await {
                Event::Status(oxdive_core::provider::SessionStatus::Paused) => paused = true,
                _ => {}
            }
        }
        assert!(paused);
    }

    #[tokio::test]
    async fn unparseable_retries_once_then_errors() {
        let server = MockServer::start().await;
        reply(&server, msg("garbage no format")).await;
        let p = GuiModelProvider;
        let mut s = p.start(cfg(&format!("{}/v1", server.uri()))).await.unwrap();
        let mut rx = s.take_events().unwrap();
        s.prompt(Prompt {
            text: "t".into(),
            observation: Some(obs()),
            results: None,
        })
        .await
        .unwrap();
        match next_ev(&mut rx).await {
            Event::Error(e) => assert!(e.contains("unparseable"), "{e}"),
            e => panic!("{e:?}"),
        }
        // two posts happened (initial + corrective retry)
        let reqs = server.received_requests().await.unwrap();
        assert!(reqs.len() >= 2, "expected retry post, got {}", reqs.len());
    }

    #[tokio::test]
    async fn repeat_guard_ends_after_third_identical() {
        let server = MockServer::start().await;
        reply(&server, msg("Action: click(point='<point>5 5</point>')")).await;
        let p = GuiModelProvider;
        let mut s = p.start(cfg(&format!("{}/v1", server.uri()))).await.unwrap();
        let mut rx = s.take_events().unwrap();
        let mut done = false;
        for i in 0..3 {
            s.prompt(Prompt {
                text: String::new(),
                observation: Some(obs()),
                results: if i == 0 {
                    None
                } else {
                    Some(vec![TurnResult {
                        call_id: format!("dsl-{i}"),
                        ok: true,
                        error: None,
                        summary: "clicked".into(),
                    }])
                },
            })
            .await
            .unwrap();
            // first turn has the task text though — seed on turn 1
            loop {
                match next_ev(&mut rx).await {
                    Event::Done { summary } => {
                        assert_eq!(summary, "stuck repeating action");
                        done = true;
                        break;
                    }
                    Event::ActionBatch(_) => break,
                    _ => {}
                }
            }
            if done {
                break;
            }
        }
        assert!(done, "repeat guard never fired");
        // results text reached the model
        let reqs = server.received_requests().await.unwrap();
        let body = String::from_utf8_lossy(&reqs[1].body);
        assert!(body.contains("step result"), "{body}");
    }

    #[tokio::test]
    async fn steer_lands_in_next_request() {
        let server = MockServer::start().await;
        reply(&server, msg("Action: wait()")).await;
        let p = GuiModelProvider;
        let mut s = p.start(cfg(&format!("{}/v1", server.uri()))).await.unwrap();
        let mut rx = s.take_events().unwrap();
        s.prompt(Prompt {
            text: "task".into(),
            observation: Some(obs()),
            results: None,
        })
        .await
        .unwrap();
        let _ = next_ev(&mut rx).await; // batch
        s.steer("go back instead".into()).await.unwrap();
        s.prompt(Prompt {
            text: String::new(),
            observation: Some(obs()),
            results: None,
        })
        .await
        .unwrap();
        let _ = next_ev(&mut rx).await;
        let reqs = server.received_requests().await.unwrap();
        let body = String::from_utf8_lossy(&reqs[1].body);
        assert!(body.contains("user steers: go back instead"), "{body}");
    }
}
