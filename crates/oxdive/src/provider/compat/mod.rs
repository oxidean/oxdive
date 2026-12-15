//! OpenAI-compatible chat-completions provider — Ollama, Ninfer,
//! LiteLLM, vLLM, LM Studio, OpenAI (`context/decisions/compat-*.md`).

mod history;
mod sse;
#[cfg(test)]
mod tests;
mod tools;
mod wire;

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use futures_util::StreamExt;
use oxdive_core::action::Action;
use oxdive_core::computer::{AxTree, Frame, FrameFormat, Observation};
use oxdive_core::provider::{Event, Provider, Session, SessionCfg, SessionStatus};
use oxdive_core::{Error, Result};
use tokio::sync::{Mutex, mpsc};

use history::HistoryCfg;
use sse::{DeltaAssembler, SseDecoder, SseEvent};
use tools::Mode;
use wire::{AssistantMessage, ChatMessage, ChatRequest, ChatResponse, Part};

const EVENTS_CAP: usize = 256;
const SYSTEM_PROMPT: &str = "You are OxDive's desktop-driving model. You operate the user's \
computer by emitting tool calls. Prefer AX targets over raw coordinates when the \
accessibility tree offers them. Mark any action that changes durable state or is \
hard to undo as consequential:true. Finish with the `done` action when the task is \
complete; ask the user with `ask_user` when blocked.";

const JSON_MODE_ADDENDUM: &str = "This endpoint does not support tool calls. Instead, reply \
with EXACTLY one JSON array of action objects — no prose, no fences — e.g. \
[{\"action\":\"wait\",\"ms\":100}]. Action variants and fields follow the same schema as \
the `computer` tool's `actions` items.";

/// `CompatProvider` — `provider_id: "openai-compat"`.
pub struct CompatProvider;

#[derive(Debug)]
struct CompatCfg {
    model: String,
    base_url: String,
    api_key: Option<String>,
    headers: Vec<(String, String)>,
    vision: bool,
    temperature: Option<f64>,
    max_tokens: Option<u64>,
    history: HistoryCfg,
}

impl CompatCfg {
    fn from(cfg: SessionCfg) -> Result<Self> {
        let ex = &cfg.extra;
        let model = cfg
            .model
            .ok_or_else(|| Error::Provider("openai-compat requires --model".to_string()))?;
        let base_url = cfg
            .base_url
            .unwrap_or_else(|| "http://localhost:11434/v1".into());
        let key_env = ex
            .get("api_key_env")
            .and_then(|v| v.as_str())
            .unwrap_or("OPENAI_API_KEY");
        let api_key = std::env::var(key_env).ok();
        let headers = ex
            .get("headers")
            .and_then(|v| v.as_object())
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                    .collect()
            })
            .unwrap_or_default();
        Ok(Self {
            model,
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key,
            headers,
            vision: ex.get("vision").and_then(|v| v.as_bool()).unwrap_or(false),
            temperature: ex.get("temperature").and_then(|v| v.as_f64()),
            max_tokens: ex.get("max_tokens").and_then(|v| v.as_u64()),
            history: HistoryCfg {
                max_turns: ex.get("max_turns").and_then(|v| v.as_u64()).unwrap_or(40) as usize,
                max_context_chars: ex
                    .get("max_context_chars")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(200_000) as usize,
            },
        })
    }

    fn chat_url(&self) -> String {
        format!("{}/chat/completions", self.base_url)
    }
}

#[async_trait]
impl Provider for CompatProvider {
    async fn start(&self, cfg: SessionCfg) -> Result<Box<dyn Session>> {
        let cfg = CompatCfg::from(cfg)?;
        let mut b = reqwest::Client::builder();
        if let Some(k) = &cfg.api_key {
            let mut h = reqwest::header::HeaderMap::new();
            h.insert(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {k}")
                    .parse()
                    .map_err(|_| Error::Provider("bad api key chars".to_string()))?,
            );
            b = b.default_headers(h);
        }
        let http = b
            .build()
            .map_err(|e| Error::Provider(format!("http client: {e}")))?;
        let mode = probe(&http, &cfg).await;
        Ok(Box::new(CompatSession::new(http, cfg, mode)))
    }
}

/// Mode probe — one minimal tool-bearing request, classified per
/// `compat-tool-surface.md`. Never fails: worst case is JsonPrompt.
async fn probe(http: &reqwest::Client, cfg: &CompatCfg) -> Mode {
    let req = ChatRequest {
        model: cfg.model.clone(),
        messages: vec![
            ChatMessage::system(
                "You are a tool-use probe. Reply ONLY by calling the `computer` tool.",
            ),
            ChatMessage::user(
                "Call the `computer` tool with actions [{\"action\":\"wait\",\"ms\":1}].",
            ),
        ],
        tools: Some(vec![tools::computer_tool()]),
        tool_choice: None,
        stream: Some(false),
        temperature: Some(0.0),
        max_tokens: Some(128),
    };
    let Ok(resp) = post(http, cfg, &req).await else {
        return Mode::JsonPrompt; // endpoint-level failure → degraded mode
    };
    match resp.status() {
        s if s.is_success() => {}
        s if s.as_u16() == 400 || s.as_u16() == 404 || s.as_u16() == 501 => {
            return Mode::JsonPrompt;
        }
        _ => return Mode::JsonPrompt,
    }
    let Ok(body) = resp.json::<ChatResponse>().await else {
        return Mode::JsonPrompt;
    };
    let Some(msg) = body.choices.into_iter().next().map(|c| c.message) else {
        return Mode::JsonPrompt;
    };
    match &msg.tool_calls {
        Some(calls) if !calls.is_empty() => {
            match tools::parse_tool_calls(Mode::BatchedTools, calls) {
                Ok(_) => Mode::BatchedTools,
                Err(_) => Mode::PerActionTools,
            }
        }
        _ => Mode::JsonPrompt,
    }
}

async fn post(
    http: &reqwest::Client,
    cfg: &CompatCfg,
    req: &ChatRequest,
) -> reqwest::Result<reqwest::Response> {
    let mut r = http.post(cfg.chat_url()).json(req);
    for (k, v) in &cfg.headers {
        r = r.header(k.as_str(), v.as_str());
    }
    r.send().await
}

struct Shared {
    messages: Vec<ChatMessage>,
    /// FIFO of tool_call ids awaiting a result — protocol requires a
    /// `role:"tool"` reply for every issued call before the next turn.
    pending_calls: VecDeque<String>,
    cancelled: bool,
}

/// The live compat session.
pub struct CompatSession {
    shared: Arc<Mutex<Shared>>,
    http: reqwest::Client,
    cfg: Arc<CompatCfg>,
    mode: Mode,
    streaming: Arc<AtomicBool>,
    tx: mpsc::Sender<Event>,
    rx: std::sync::Mutex<Option<mpsc::Receiver<Event>>>,
    in_flight: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl CompatSession {
    fn new(http: reqwest::Client, cfg: CompatCfg, mode: Mode) -> Self {
        let (tx, rx) = mpsc::channel(EVENTS_CAP);
        let mut system = SYSTEM_PROMPT.to_string();
        if mode == Mode::JsonPrompt {
            system.push_str("\n\n");
            system.push_str(JSON_MODE_ADDENDUM);
        }
        Self {
            shared: Arc::new(Mutex::new(Shared {
                messages: vec![ChatMessage::system(system)],
                pending_calls: VecDeque::new(),
                cancelled: false,
            })),
            http,
            cfg: Arc::new(cfg),
            mode,
            streaming: Arc::new(AtomicBool::new(true)),
            tx,
            rx: std::sync::Mutex::new(Some(rx)),
            in_flight: Mutex::new(None),
        }
    }

    /// Cheap events may drop under pressure; sacred ones must not
    /// (`executor-dispatch` ADR).
    async fn emit(tx: &mpsc::Sender<Event>, ev: Event) {
        match &ev {
            Event::Chunk(_) => {
                let _ = tx.try_send(ev);
            }
            _ => {
                let _ = tx.send(ev).await;
            }
        }
    }

    /// Append the round's results + user turn to history, then spawn
    /// the completion round-trip.
    async fn queue_turn(&self, prompt: oxdive_core::provider::Prompt) {
        let mut sh = self.shared.lock().await;
        if sh.cancelled {
            return;
        }
        // results → role:"tool" replies; unclaimed ids closed out so the
        // protocol stays valid when a batch was cut short.
        if let Some(results) = prompt.results {
            for r in results {
                let id = sh
                    .pending_calls
                    .pop_front()
                    .unwrap_or_else(|| r.call_id.clone());
                let content = match &r.error {
                    Some(e) => format!("error: {e}"),
                    None => r.summary.clone(),
                };
                sh.messages.push(ChatMessage::tool_result(id, content));
            }
            while let Some(id) = sh.pending_calls.pop_front() {
                sh.messages.push(ChatMessage::tool_result(
                    id,
                    "not executed: superseded".to_string(),
                ));
            }
        }
        sh.messages.push(user_message(
            &prompt.text,
            prompt.observation.as_ref(),
            self.cfg.vision,
        ));
        let size = history::compact(&mut sh.messages, &self.cfg.history);
        if size > self.cfg.history.max_context_chars {
            let tx = self.tx.clone();
            tokio::spawn(async move {
                Self::emit(&tx, Event::Error("context budget exceeded".into())).await;
            });
        }
    }

    /// Abort any in-flight round and spawn a fresh completion with the
    /// current history. Called after `queue_turn`/`steer` mutate
    /// messages — restart semantics are what make mid-run steering real.
    async fn spawn_round(&self) {
        {
            let sh = self.shared.lock().await;
            if sh.cancelled {
                return;
            }
        }
        if let Some(h) = self.in_flight.lock().await.take() {
            h.abort();
        }
        let shared = self.shared.clone();
        let http = self.http.clone();
        let cfg = self.cfg.clone();
        let tx = self.tx.clone();
        let mode = self.mode;
        let streaming = self.streaming.clone();
        let handle = tokio::spawn(async move {
            round_trip(shared, http, cfg, mode, streaming, tx).await;
        });
        *self.in_flight.lock().await = Some(handle);
    }
}

#[async_trait]
impl Session for CompatSession {
    async fn prompt(&self, prompt: oxdive_core::provider::Prompt) -> Result<()> {
        self.queue_turn(prompt).await;
        self.spawn_round().await;
        Ok(())
    }

    async fn steer(&self, text: String) -> Result<()> {
        {
            let mut sh = self.shared.lock().await;
            if sh.cancelled {
                return Err(Error::Provider("session cancelled".to_string()));
            }
            sh.messages.push(ChatMessage::user(text));
        }
        // Real mid-run steering: restart the round with the new message.
        self.spawn_round().await;
        Ok(())
    }

    async fn cancel(&self) -> Result<()> {
        {
            let mut sh = self.shared.lock().await;
            sh.cancelled = true;
        }
        if let Some(h) = self.in_flight.lock().await.take() {
            h.abort();
        }
        Ok(())
    }

    fn take_events(&mut self) -> Option<mpsc::Receiver<Event>> {
        self.rx.lock().unwrap().take()
    }
}

fn user_message(text: &str, obs: Option<&Observation>, vision: bool) -> ChatMessage {
    let mut parts = vec![Part::text(text.to_string())];
    if let Some(o) = obs {
        if let Some(ax) = &o.ax {
            parts.push(Part::text(format!("[accessibility-tree]\n{}", ax_text(ax))));
        }
        if vision && let Some(f) = &o.frame {
            parts.push(Part::image(frame_data_url(f)));
        }
    }
    ChatMessage::user_parts(parts)
}

fn ax_text(ax: &AxTree) -> String {
    serde_json::to_string(ax).unwrap_or_else(|_| "{}".into())
}

fn frame_data_url(f: &Frame) -> String {
    use base64::Engine;
    match f.format {
        FrameFormat::Png => {
            format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(&f.data)
            )
        }
        FrameFormat::Rgba => {
            // Encode raw RGBA → PNG for the wire.
            let png = image::RgbaImage::from_raw(f.width, f.height, f.data.to_vec())
                .and_then(|img| {
                    let mut buf = std::io::Cursor::new(Vec::new());
                    image::DynamicImage::ImageRgba8(img)
                        .write_to(&mut buf, image::ImageFormat::Png)
                        .ok()?;
                    Some(buf.into_inner())
                })
                .unwrap_or_default();
            format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(png)
            )
        }
    }
}

/// One completion round-trip: request → stream/non-stream decode →
/// events + history update. Runs as a spawned task.
async fn round_trip(
    shared: Arc<Mutex<Shared>>,
    http: reqwest::Client,
    cfg: Arc<CompatCfg>,
    mode: Mode,
    streaming: Arc<AtomicBool>,
    tx: mpsc::Sender<Event>,
) {
    let (messages, want_stream) = {
        let sh = shared.lock().await;
        (sh.messages.clone(), streaming.load(Ordering::Relaxed))
    };
    let req = ChatRequest {
        model: cfg.model.clone(),
        messages,
        tools: match mode {
            Mode::BatchedTools => Some(vec![tools::computer_tool()]),
            Mode::PerActionTools => Some(tools::per_action_tools()),
            Mode::JsonPrompt => None,
        },
        tool_choice: None,
        stream: Some(want_stream),
        temperature: cfg.temperature,
        max_tokens: cfg.max_tokens,
    };

    let mut resp = match post(&http, &cfg, &req).await {
        Ok(r) => r,
        Err(e) => {
            CompatSession::emit(&tx, Event::Error(format!("request failed: {e}"))).await;
            return;
        }
    };

    // One-shot non-streaming fallback when SSE is rejected.
    if want_stream && !resp.status().is_success() {
        streaming.store(false, Ordering::Relaxed);
        let req2 = ChatRequest {
            stream: Some(false),
            ..req
        };
        resp = match post(&http, &cfg, &req2).await {
            Ok(r) => r,
            Err(e) => {
                CompatSession::emit(&tx, Event::Error(format!("retry failed: {e}"))).await;
                return;
            }
        };
        if !resp.status().is_success() {
            let code = resp.status();
            let body = resp.text().await.unwrap_or_default();
            CompatSession::emit(&tx, Event::Error(format!("HTTP {code}: {body}"))).await;
            return;
        }
        finish_non_streaming(resp, shared, mode, tx).await;
        return;
    }

    // Decide stream vs not by the RESPONSE content-type, not the
    // request flag — a server that ignores `stream:true` returns JSON
    // and must be decoded as a normal response.
    let is_sse = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.starts_with("text/event-stream"))
        .unwrap_or(false);
    if want_stream && is_sse {
        finish_streaming(resp, shared, mode, tx).await;
    } else {
        finish_non_streaming(resp, shared, mode, tx).await;
    }
}

async fn finish_non_streaming(
    resp: reqwest::Response,
    shared: Arc<Mutex<Shared>>,
    mode: Mode,
    tx: mpsc::Sender<Event>,
) {
    let parsed: std::result::Result<ChatResponse, _> = resp.json().await;
    match parsed {
        Ok(r) => match r.choices.into_iter().next() {
            Some(c) => handle_assistant(c.message, shared, mode, tx).await,
            None => {
                CompatSession::emit(&tx, Event::Error("empty choices".into())).await;
            }
        },
        Err(e) => {
            CompatSession::emit(&tx, Event::Error(format!("bad response JSON: {e}"))).await;
        }
    }
}

async fn finish_streaming(
    resp: reqwest::Response,
    shared: Arc<Mutex<Shared>>,
    mode: Mode,
    tx: mpsc::Sender<Event>,
) {
    let mut dec = SseDecoder::new();
    let mut asm = DeltaAssembler::default();
    let mut stream = resp.bytes_stream();
    let mut saw_done = false;
    while let Some(item) = stream.next().await {
        let Ok(bytes) = item else { break };
        for ev in dec.feed(&bytes) {
            match ev {
                SseEvent::Chunk(chunk) => {
                    // surface content deltas as Chunks
                    for choice in &chunk.choices {
                        if let Some(c) = &choice.delta.content {
                            CompatSession::emit(&tx, Event::Chunk(c.clone())).await;
                        }
                    }
                    asm.push(&chunk);
                }
                SseEvent::Done => saw_done = true,
            }
        }
    }
    let _ = saw_done;
    let msg = AssistantMessage {
        content: if asm.content().is_empty() {
            None
        } else {
            Some(asm.content().to_string())
        },
        tool_calls: {
            let calls = asm.tool_calls();
            if calls.is_empty() { None } else { Some(calls) }
        },
    };
    handle_assistant(msg, shared, mode, tx).await;
}

/// Assistant message → history + events. Shared by stream/non-stream.
async fn handle_assistant(
    msg: AssistantMessage,
    shared: Arc<Mutex<Shared>>,
    mode: Mode,
    tx: mpsc::Sender<Event>,
) {
    {
        let mut sh = shared.lock().await;
        sh.messages.push(ChatMessage::assistant(msg.clone()));
    }
    match &msg.tool_calls {
        Some(calls) if !calls.is_empty() => match tools::parse_tool_calls(mode, calls) {
            Ok(batches) => {
                let mut sh = shared.lock().await;
                for (c, b) in calls.iter().zip(batches.iter()) {
                    sh.pending_calls.push_back(c.id.clone());
                    let done = b.actions.iter().find_map(|a| match a {
                        Action::Done { summary } => Some(summary.clone()),
                        _ => None,
                    });
                    drop(sh);
                    CompatSession::emit(&tx, Event::ActionBatch(b.clone())).await;
                    if let Some(s) = done {
                        CompatSession::emit(&tx, Event::Done { summary: s }).await;
                    }
                    sh = shared.lock().await;
                }
            }
            Err(e) => {
                CompatSession::emit(&tx, Event::Error(format!("unparseable tool_call: {e}"))).await;
            }
        },
        _ => {
            if mode == Mode::JsonPrompt {
                let content = msg.content.clone().unwrap_or_default();
                match tools::extract_json_actions(&content) {
                    Some(Ok(actions)) => {
                        let done = actions.iter().find_map(|a| match a {
                            Action::Done { summary } => Some(summary.clone()),
                            _ => None,
                        });
                        CompatSession::emit(
                            &tx,
                            Event::ActionBatch(oxdive_core::action::ActionBatch {
                                schema_version: oxdive_core::action::SCHEMA_VERSION,
                                actions,
                            }),
                        )
                        .await;
                        if let Some(s) = done {
                            CompatSession::emit(&tx, Event::Done { summary: s }).await;
                        }
                    }
                    Some(Err(e)) => {
                        CompatSession::emit(&tx, Event::Error(format!("{e}"))).await;
                    }
                    None => {
                        // plain text — surface as chunk + status listening
                        CompatSession::emit(&tx, Event::Chunk(content)).await;
                        CompatSession::emit(&tx, Event::Status(SessionStatus::Listening)).await;
                    }
                }
            } else if let Some(c) = &msg.content {
                if !c.is_empty() {
                    CompatSession::emit(&tx, Event::Chunk(c.clone())).await;
                }
                CompatSession::emit(&tx, Event::Status(SessionStatus::Listening)).await;
            }
        }
    }
}
