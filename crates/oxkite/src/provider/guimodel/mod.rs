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
use oxkite_core::action::ActionBatch;
use oxkite_core::computer::{Frame, FrameFormat, Observation};
use oxkite_core::provider::{Event, Prompt, Provider, Session, SessionCfg};
use oxkite_core::{Error, Result};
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
right_single(point='<point>x1 y1</point>')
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
    fn from(cfg: &SessionCfg) -> Result<Self> {
        let ex = &cfg.extra;
        let num = |k: &str, d: u32| {
            ex.get(k)
                .and_then(|v| v.as_u64())
                .map(|v| v as u32)
                .unwrap_or(d)
        };
        if let Some(t) = ex.get("gui_model.template").and_then(|v| v.as_str())
            && t != "doubao"
        {
            return Err(Error::Unsupported(format!(
                "gui_model.template {t:?} — only \"doubao\" is implemented"
            )));
        }
        Ok(Self {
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
        })
    }
}

struct Shared {
    messages: Vec<ChatMessage>,
    task: String,
    steps: u32,
    cancelled: bool,
    /// A terminal event already emitted — prompt/steer/turn must not
    /// emit or POST again (no zombie turns, no duplicate Done).
    done: bool,
    /// `call_user` parked the session — the next steer resumes it.
    paused_for_user: bool,
    /// Coord scale of the last pushed frame — resume turns reuse it.
    last_scale: f64,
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
                done: false,
                paused_for_user: false,
                last_scale: 1.0,
                last_sig: None,
                repeats: 0,
                in_flight: false,
            })),
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(120))
                .build()
                .map_err(|e| Error::Other(e.into()))?,
            cfg: Arc::new(GuiModelCfg::from(&cfg)?),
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
fn user_turn(p: &Prompt, cfg: &GuiModelCfg, first: bool) -> (ChatMessage, f64) {
    let mut parts = Vec::new();
    let mut text = String::new();
    if let Some(rs) = &p.results {
        for r in rs {
            text.push_str(&format!(
                "last action {}: {} — {}\n",
                r.call_id,
                if r.ok { "ok" } else { "failed" },
                r.summary
            ));
        }
    }
    if !p.text.is_empty() {
        if first {
            text.push_str(&p.text);
            text.push('\n');
        } else {
            text.push_str(&format!("user steers: {}\n", p.text));
        }
    }
    let mut scale = 1.0;
    if let Some(o) = &p.observation
        && let Some(f) = &o.frame
        && let Some((url, sent_w)) = frame_part(f, cfg.image_max_w)
    {
        scale = dsl::scale_for(sent_w, display_w(o).max(sent_w));
        parts.push(Part::image(url));
    }
    if !text.is_empty() {
        parts.insert(0, Part::text(text.trim_end().to_string()));
    }
    if parts.is_empty() {
        parts.push(Part::text("(no change)".into()));
    }
    (ChatMessage::user_parts(parts), scale)
}

/// True when the shared state already swallowed a terminal — turn()
/// checks this under the lock before every emit so cancel/Done racing
/// a live POST suppresses any post-terminal events.
fn dead(s: &Shared) -> bool {
    s.cancelled || s.done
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
        let body: String = v.to_string().chars().take(300).collect();
        return Err(Error::Provider(format!("gui-model HTTP {status}: {body}")));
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
                if dead(&shared.lock().unwrap()) {
                    break; // cancel/Done raced this POST — stay silent
                }
                if let Some(t) = &parsed.thought {
                    emit(&tx, Event::Chunk(t.clone())).await;
                }
                // batch first — actions precede the terminal event in
                // channel order so the loop executes them first.
                if !parsed.actions.is_empty() && (parsed.done.is_some() || parsed.call_user) {
                    emit(
                        &tx,
                        Event::ActionBatch(ActionBatch {
                            schema_version: oxkite_core::action::SCHEMA_VERSION,
                            actions: parsed.actions.clone(),
                        }),
                    )
                    .await;
                }
                if let Some(d) = parsed.done {
                    shared.lock().unwrap().done = true;
                    emit(&tx, Event::Done { summary: d }).await;
                    break;
                }
                if parsed.call_user {
                    shared.lock().unwrap().paused_for_user = true;
                    emit(&tx, Event::Chunk("🙋 agent asks for your help".into())).await;
                    emit(
                        &tx,
                        Event::Status(oxkite_core::provider::SessionStatus::Paused),
                    )
                    .await;
                    break;
                }
                // repeat guard — structured signature over ALL actions
                // (variant + coords), identical 3× in a row → drop the
                // batch and Done ("stuck").
                let sig = parsed
                    .actions
                    .iter()
                    .map(|a| format!("{a:?}").chars().take(60).collect::<String>())
                    .collect::<Vec<_>>()
                    .join("|");
                let stuck = {
                    let mut s = shared.lock().unwrap();
                    if s.last_sig.as_deref() == Some(&sig) {
                        s.repeats += 1;
                    } else {
                        s.repeats = 0;
                        s.last_sig = Some(sig);
                    }
                    if s.repeats >= 2 {
                        s.done = true;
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
                if !parsed.actions.is_empty() {
                    emit(
                        &tx,
                        Event::ActionBatch(ActionBatch {
                            schema_version: oxkite_core::action::SCHEMA_VERSION,
                            actions: parsed.actions,
                        }),
                    )
                    .await;
                }
                break;
            }
            Err(e) if attempt == 0 => {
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
        let first;
        {
            let s = self.shared.lock().unwrap();
            if s.cancelled {
                return Err(Error::Provider("session cancelled".into()));
            }
            if s.done {
                return Ok(()); // terminal already emitted — no zombie turns
            }
            first = s.messages.is_empty();
        }
        let (msg, scale) = user_turn(&p, &self.cfg, first);
        {
            let mut s = self.shared.lock().unwrap();
            if first {
                // first turn — seed system template + task
                s.task = p.text.clone();
                s.messages.push(ChatMessage::system(
                    SYSTEM_TMPL.replace("{instruction}", &p.text),
                ));
            }
            s.messages.push(msg);
            s.last_scale = scale;
            if s.in_flight {
                // a turn is already POSTing — the new message lands in
                // history and is picked up by the next prompt call.
                return Ok(());
            }
            s.steps += 1;
            if s.steps > self.cfg.max_steps {
                s.done = true;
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
        let scale;
        {
            let mut s = self.shared.lock().unwrap();
            if s.cancelled {
                return Err(Error::Provider("session cancelled".into()));
            }
            if s.done {
                return Ok(());
            }
            if s.messages.is_empty() {
                // steer before the first prompt — seed the template so
                // the system role stays first in history.
                s.task = text.clone();
                s.messages.push(ChatMessage::system(
                    SYSTEM_TMPL.replace("{instruction}", &text),
                ));
            }
            s.messages
                .push(ChatMessage::user(format!("user steers: {text}")));
            if !s.paused_for_user || s.in_flight {
                // normal steer — picked up by the next loop prompt().
                return Ok(());
            }
            // resume after call_user — no batch will drive the next
            // prompt() so the steer itself must spawn the turn.
            s.paused_for_user = false;
            s.steps += 1;
            s.in_flight = true;
            scale = s.last_scale;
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

    async fn cancel(&self) -> Result<()> {
        let mut s = self.shared.lock().unwrap();
        s.cancelled = true;
        let tx = self.tx.clone();
        tokio::spawn(async move {
            emit(
                &tx,
                Event::Status(oxkite_core::provider::SessionStatus::Done),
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
    use oxkite_core::action::Action;
    use oxkite_core::action::Rect;
    use oxkite_core::computer::{DisplayInfo, Frame, FrameFormat, Observation};
    use oxkite_core::provider::TurnResult;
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
            warnings: Vec::new(),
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
                oxkite_core::action::Target::Point { x, y, .. } => {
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
            if let Event::Status(oxkite_core::provider::SessionStatus::Paused) =
                next_ev(&mut rx2).await
            {
                paused = true;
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
                        data: Vec::new(),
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
        assert!(body.contains("last action"), "{body}");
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

    #[tokio::test]
    async fn steer_resumes_after_calluser_pause() {
        // The critical deadlock path: call_user → Paused (no batch →
        // no loop-driven prompt); the answering steer must spawn the
        // resume turn itself. Model keeps returning call_user, so a
        // second Paused proves the resume POST happened.
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_json(msg("Action: call_user()")))
            .expect(2) // pause turn + resume turn
            .mount(&server)
            .await;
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
        let mut pauses = 0;
        for _ in 0..2 {
            if let Event::Status(oxkite_core::provider::SessionStatus::Paused) =
                next_ev(&mut rx).await
            {
                pauses += 1;
            }
        }
        assert_eq!(pauses, 1);
        // user answers → steer spawns the resume turn itself
        s.steer("you are logged in now".into()).await.unwrap();
        let mut second = false;
        for _ in 0..2 {
            if let Event::Status(oxkite_core::provider::SessionStatus::Paused) =
                next_ev(&mut rx).await
            {
                second = true;
            }
        }
        assert!(second, "steer never resumed the session");
        let reqs2 = server.received_requests().await.unwrap();
        assert_eq!(reqs2.len(), 2);
        let body = String::from_utf8_lossy(&reqs2[1].body);
        assert!(
            body.contains("user steers: you are logged in now"),
            "{body}"
        );
    }

    #[tokio::test]
    async fn prompt_after_done_spawns_no_turn() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(msg("Action: finished(content='d')")),
            )
            .expect(1)
            .mount(&server)
            .await;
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
        let _ = next_ev(&mut rx).await; // Done
        // stray prompt after terminal → silently ignored, no POST
        s.prompt(Prompt {
            text: "more".into(),
            observation: Some(obs()),
            results: None,
        })
        .await
        .unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn actions_before_finished_still_execute() {
        let server = MockServer::start().await;
        reply(
            &server,
            msg("Action: click(point='<point>1 1</point>')
finished(content='bye')"),
        )
        .await;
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
        let mut seq = Vec::new();
        for _ in 0..2 {
            seq.push(match next_ev(&mut rx).await {
                Event::ActionBatch(_) => "batch",
                Event::Done { .. } => "done",
                _ => "other",
            });
        }
        assert_eq!(seq, ["batch", "done"]);
    }
}
