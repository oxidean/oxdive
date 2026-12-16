//! OpenAI-compatible chat-completions provider — Ollama, Ninfer,
//! LiteLLM, vLLM, LM Studio, OpenAI (`context/decisions/compat-*.md`).

pub(crate) mod history;
pub(crate) mod sse;
#[cfg(test)]
mod tests;
mod tools;
pub(crate) mod wire;

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use futures_util::{FutureExt, StreamExt};
use oxdive_core::action::Action;
use oxdive_core::computer::{AxTree, Observation};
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
[{\"action\":\"wait\",\"ms\":100}]. Valid actions:\n";

const GUIDE_MODE_ADDENDUM: &str = "GUIDE MODE: you are guiding the user, not acting. Emit \
only annotate, pointer_emphasis, clear_annotations, ask_user, and done actions. Do not \
emit click, key, type, scroll, drag, or move actions — they will not be executed; \
describe the step and point at the target instead.";

/// `CompatProvider` — `provider_id: "openai-compat"`.
pub struct CompatProvider;

#[derive(Debug)]
struct CompatCfg {
    model: String,
    base_url: String,
    api_key: Option<String>,
    headers: Vec<(String, String)>,
    vision: bool,
    /// Guide vs Do — drives the system preamble addendum.
    session_mode: oxdive_core::SessionMode,
    /// Merged user instructions (custom-instructions ADR) — appended
    /// to the system prompt as `## User instructions`.
    instructions: Option<String>,
    temperature: Option<f64>,
    max_tokens: Option<u64>,
    history: HistoryCfg,
    /// `extra["tool_mode"]`: auto = probe ladder; pinned modes skip the
    /// probe entirely (compat-tool-mode-override.md).
    tool_mode: ToolMode,
}

/// `extra["tool_mode"]` — auto (default), or pin the session's tool
/// wire shape and skip the probe.
#[derive(Debug, Clone, Copy, PartialEq)]
enum ToolMode {
    Auto,
    ToolCalls,
    JsonPrompt,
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
            session_mode: match ex.get("mode") {
                // Fail closed — a typo must not silently enable actuation.
                Some(v) => {
                    serde_json::from_value::<oxdive_core::SessionMode>(v.clone()).map_err(|_| {
                        Error::Provider(format!(
                            "unrecognized mode {v} — expected \"do\" or \"guide\""
                        ))
                    })?
                }
                None => oxdive_core::SessionMode::Do,
            },
            instructions: ex
                .get("instructions")
                .and_then(|v| v.as_str())
                .map(str::to_owned)
                .filter(|t| !t.is_empty()),
            temperature: ex.get("temperature").and_then(|v| v.as_f64()),
            max_tokens: ex.get("max_tokens").and_then(|v| v.as_u64()),
            history: HistoryCfg {
                max_turns: ex.get("max_turns").and_then(|v| v.as_u64()).unwrap_or(40) as usize,
                max_context_chars: ex
                    .get("max_context_chars")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(200_000) as usize,
            },
            tool_mode: match ex.get("tool_mode").and_then(|v| v.as_str()) {
                None | Some("auto") => ToolMode::Auto,
                Some("toolcalls") => ToolMode::ToolCalls,
                Some("jsonprompt") => ToolMode::JsonPrompt,
                Some(other) => {
                    eprintln!(
                        "oxdive: unrecognized tool_mode {other:?} — falling back to \"auto\""
                    );
                    ToolMode::Auto
                }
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
        let mut b = reqwest::Client::builder().connect_timeout(Duration::from_secs(15));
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
        // The channel is hoisted into start() so the probe can emit the
        // interim `mode: probing…` chunk during retry waits.
        let (tx, rx) = mpsc::channel(EVENTS_CAP);
        let outcome = match cfg.tool_mode {
            ToolMode::Auto => probe(&http, &cfg, &tx).await,
            ToolMode::ToolCalls => ProbeOutcome {
                mode: Mode::BatchedTools,
                reason: None,
                pinned: true,
            },
            ToolMode::JsonPrompt => ProbeOutcome {
                mode: Mode::JsonPrompt,
                reason: None,
                pinned: true,
            },
        };
        Ok(Box::new(CompatSession::new(http, cfg, outcome, tx, rx)))
    }
}

/// Why a session settled on `JsonPrompt` — suffixed onto the `mode:`
/// chunk so a degrade is self-explanatory rather than silent.
#[derive(Debug, Clone, Copy)]
enum ProbeReason {
    /// Endpoint 4xx'd `tool_choice: "required"` and the fallback
    /// (tool_choice omitted) still yielded no tool calls.
    RejectedToolChoice,
    /// Transport error / 5xx / unparseable body through all retries.
    Unreachable,
    /// Live endpoint answered in prose — tools went out, none came back.
    NoToolCalls,
}

impl ProbeReason {
    fn suffix(self) -> &'static str {
        match self {
            Self::RejectedToolChoice => "endpoint rejected tool_choice",
            Self::Unreachable => "probe unreachable after retries",
            Self::NoToolCalls => "model answered in prose",
        }
    }
}

/// `probe()` result — the settled mode plus why (reason only populates
/// on JsonPrompt) and whether the mode came from a pinned override.
struct ProbeOutcome {
    mode: Mode,
    reason: Option<ProbeReason>,
    pinned: bool,
}

/// One probe phase's reply classification.
enum ProbeReply {
    ToolCalls(Mode),
    /// 200 with no tool_calls in the first choice.
    Prose,
    /// 4xx — endpoint is alive but rejected the request shape.
    Rejected,
    /// Transport error / 5xx / unparseable body through all retries.
    Unreachable,
}

const PROBE_RETRY_DELAYS: [Duration; 2] = [Duration::from_secs(2), Duration::from_secs(5)];

fn probe_request(cfg: &CompatCfg, require_tool_call: bool) -> ChatRequest {
    ChatRequest {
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
        tool_choice: require_tool_call.then(|| serde_json::json!("required")),
        stream: Some(false),
        temperature: Some(0.0),
        max_tokens: Some(128),
    }
}

/// One probe phase: up to 3 attempts (initial + 2 retries at +2s/+5s)
/// on transport/5xx/unparseable failures. 4xx classifies Rejected
/// immediately — the endpoint is alive, just schema-narrow.
async fn probe_attempt(
    http: &reqwest::Client,
    cfg: &CompatCfg,
    require_tool_call: bool,
    tx: &mpsc::Sender<Event>,
) -> ProbeReply {
    let mut malformed_once = false;
    for attempt in 0..3 {
        if attempt > 0 {
            let _ = tx.send(Event::Chunk("mode: probing…".into())).await;
            tokio::time::sleep(PROBE_RETRY_DELAYS[attempt - 1]).await;
        }
        let Ok(resp) = post(http, cfg, &probe_request(cfg, require_tool_call)).await else {
            continue;
        };
        if !resp.status().is_success() {
            if resp.status().is_client_error() {
                return ProbeReply::Rejected;
            }
            continue; // 5xx or anything else → transient
        }
        let Ok(body) = resp.json::<ChatResponse>().await else {
            continue; // unparseable — couldn't establish anything; retry
        };
        let Some(msg) = body.choices.into_iter().next().map(|c| c.message) else {
            continue;
        };
        match &msg.tool_calls {
            Some(calls) if !calls.is_empty() => {
                match tools::parse_tool_calls(Mode::BatchedTools, calls) {
                    Ok(_) => return ProbeReply::ToolCalls(Mode::BatchedTools),
                    Err(_) if !malformed_once => {
                        malformed_once = true;
                        continue; // malformed once → one retry in-phase
                    }
                    Err(_) => return ProbeReply::ToolCalls(Mode::PerActionTools),
                }
            }
            _ => return ProbeReply::Prose,
        }
    }
    ProbeReply::Unreachable
}

/// Mode probe — a classified retry ladder, per `compat-probe-ladder.md`.
/// Phase 1 probes with `tool_choice: "required"`; a 4xx (endpoint can't
/// parse the enum — Ninfer, older ollama, LiteLLM routes) falls through
/// to Phase 2's identical request minus the field. Transient failures
/// retry within each phase on a bounded budget (~7s worst case). Never
/// fails: worst case is JsonPrompt with a reason.
async fn probe(http: &reqwest::Client, cfg: &CompatCfg, tx: &mpsc::Sender<Event>) -> ProbeOutcome {
    let (mode, reason) = match probe_attempt(http, cfg, true, tx).await {
        ProbeReply::ToolCalls(mode) => (mode, None),
        ProbeReply::Prose => (Mode::JsonPrompt, Some(ProbeReason::NoToolCalls)),
        ProbeReply::Unreachable => (Mode::JsonPrompt, Some(ProbeReason::Unreachable)),
        ProbeReply::Rejected => match probe_attempt(http, cfg, false, tx).await {
            ProbeReply::ToolCalls(mode) => (mode, None),
            ProbeReply::Unreachable => (Mode::JsonPrompt, Some(ProbeReason::Unreachable)),
            ProbeReply::Prose | ProbeReply::Rejected => {
                (Mode::JsonPrompt, Some(ProbeReason::RejectedToolChoice))
            }
        },
    };
    ProbeOutcome {
        mode,
        reason,
        pinned: false,
    }
}

async fn post(
    http: &reqwest::Client,
    cfg: &CompatCfg,
    req: &ChatRequest,
) -> reqwest::Result<reqwest::Response> {
    let mut r = http.post(cfg.chat_url()).json(req);
    if !cfg.headers.is_empty() {
        // HeaderMap::insert replaces per key — user headers override
        // defaults (e.g. Authorization) rather than duplicating them.
        let mut h = reqwest::header::HeaderMap::new();
        for (k, v) in &cfg.headers {
            if let (Ok(n), Ok(val)) = (
                k.parse::<reqwest::header::HeaderName>(),
                v.parse::<reqwest::header::HeaderValue>(),
            ) {
                h.insert(n, val);
            }
        }
        r = r.headers(h);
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
    fn new(
        http: reqwest::Client,
        cfg: CompatCfg,
        outcome: ProbeOutcome,
        tx: mpsc::Sender<Event>,
        rx: mpsc::Receiver<Event>,
    ) -> Self {
        let mode = outcome.mode;
        let mut system = SYSTEM_PROMPT.to_string();
        if mode == Mode::JsonPrompt {
            system.push_str("\n\n");
            system.push_str(JSON_MODE_ADDENDUM);
            // WI-0020: the tool schema is never sent in this mode —
            // inline the enumeration so the model can't hallucinate.
            system.push_str(oxdive_core::action::ACTION_VARIANTS);
        }
        if cfg.session_mode == oxdive_core::SessionMode::Guide {
            system.push_str("\n\n");
            system.push_str(GUIDE_MODE_ADDENDUM);
        }
        if let Some(instr) = &cfg.instructions {
            system.push_str("\n\n## User instructions\n");
            system.push_str(instr);
        }
        // Announce the settled mode + initial status per spec §CompatSession.
        // Degrades carry their reason; pinned modes say so.
        let suffix = if outcome.pinned {
            " (pinned)".to_string()
        } else {
            outcome
                .reason
                .map(|r| format!(" ({})", r.suffix()))
                .unwrap_or_default()
        };
        let _ = tx.try_send(Event::Chunk(format!("mode: {mode:?}{suffix}")));
        let _ = tx.try_send(Event::Status(SessionStatus::Listening));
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

    /// Append the round's results + user turn to history.
    /// Returns whether a completion round should be spawned.
    async fn queue_turn(&self, prompt: oxdive_core::provider::Prompt) -> QueueOutcome {
        let mut sh = self.shared.lock().await;
        if sh.cancelled {
            return QueueOutcome::Skip;
        }
        // results → role:"tool" replies keyed by call_id when the result
        // names a pending call; FIFO positional otherwise.
        // WI-0019: perception payloads collected from this round's
        // results ride the user turn (tool messages are text-only on
        // most compat endpoints).
        let turn_data: Vec<oxdive_core::computer::OutcomeData> = prompt
            .results
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .flat_map(|r| r.data.iter().cloned())
            .collect();
        if let Some(results) = prompt.results {
            for r in results {
                let id = match_pending(&mut sh.pending_calls, &r.call_id);
                let content = match &r.error {
                    Some(e) => format!("error: {e}"),
                    None => r.summary.clone(),
                };
                sh.messages.push(ChatMessage::tool_result(id, content));
            }
        }
        // Every issued tool_call must be answered before the next user
        // message — a batch cut short (steer, results:None) leaves
        // dangling calls that providers reject with a 400.
        drain_pending(&mut sh, "not executed: superseded");
        sh.messages.push(user_message(
            &prompt.text,
            prompt.observation.as_ref(),
            self.cfg.vision,
            &turn_data,
        ));
        let size = history::compact(&mut sh.messages, &self.cfg.history);
        if size > self.cfg.history.max_context_chars {
            // Terminal per the loop's Event::Error semantics — the
            // over-budget request is never sent.
            return QueueOutcome::OverBudget;
        }
        QueueOutcome::Send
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
            // A panic inside the round must surface — a dead task
            // hanging silently looks exactly like a stalled session.
            let res = std::panic::AssertUnwindSafe(round_trip(
                shared,
                http,
                cfg,
                mode,
                streaming,
                tx.clone(),
            ))
            .catch_unwind()
            .await;
            if res.is_err() {
                CompatSession::emit(&tx, Event::Error("internal: round panicked".into())).await;
            }
        });
        *self.in_flight.lock().await = Some(handle);
    }
}

/// Whether `queue_turn` produced a sendable turn.
enum QueueOutcome {
    Send,
    /// Cancelled — nothing to do.
    Skip,
    /// History still exceeds `max_context_chars` after compaction.
    OverBudget,
}

/// Pair a result with its pending tool_call: `call_id` wins when it
/// names a pending call, else FIFO positional, else the id itself.
fn match_pending(pending: &mut VecDeque<String>, call_id: &str) -> String {
    if !call_id.is_empty()
        && let Some(i) = pending.iter().position(|p| p == call_id)
    {
        return pending.remove(i).unwrap();
    }
    pending.pop_front().unwrap_or_else(|| call_id.to_string())
}

/// Close every unanswered tool_call with a synthetic result so the
/// next user message leaves a protocol-valid history.
fn drain_pending(sh: &mut Shared, reason: &str) {
    while let Some(id) = sh.pending_calls.pop_front() {
        sh.messages
            .push(ChatMessage::tool_result(id, reason.to_string()));
    }
}

#[async_trait]
impl Session for CompatSession {
    async fn prompt(&self, prompt: oxdive_core::provider::Prompt) -> Result<()> {
        match self.queue_turn(prompt).await {
            QueueOutcome::Send => self.spawn_round().await,
            QueueOutcome::OverBudget => {
                Self::emit(&self.tx, Event::Error("context budget exceeded".into())).await;
            }
            QueueOutcome::Skip => {}
        }
        Ok(())
    }

    async fn steer(&self, text: String) -> Result<()> {
        {
            let mut sh = self.shared.lock().await;
            if sh.cancelled {
                return Err(Error::Provider("session cancelled".to_string()));
            }
            // Close dangling tool_calls first — a user message over
            // unanswered calls is protocol-invalid.
            drain_pending(&mut sh, "not executed: superseded by steer");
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
        let _ = self.tx.try_send(Event::Status(SessionStatus::Done));
        Ok(())
    }

    fn take_events(&mut self) -> Option<mpsc::Receiver<Event>> {
        self.rx.lock().unwrap_or_else(|p| p.into_inner()).take()
    }
}

fn user_message(
    text: &str,
    obs: Option<&Observation>,
    vision: bool,
    data: &[oxdive_core::computer::OutcomeData],
) -> ChatMessage {
    let mut parts = vec![Part::text(text.to_string())];
    if let Some(o) = obs {
        if let Some(ax) = &o.ax {
            parts.push(Part::text(format!("[accessibility-tree]\n{}", ax_text(ax))));
        }
        if vision && let Some(f) = &o.frame {
            parts.push(Part::image(crate::computer::frame_data_url(f)));
        }
        // WI-0018: degrade notes reach the model — a blind model
        // should know it's blind and fall back to AX.
        if !o.warnings.is_empty() {
            parts.push(Part::text(format!("[warnings]\n{}", o.warnings.join("\n"))));
        }
    }
    // WI-0019: pulled perception data rides the user turn — tool
    // messages are text-only on most compat endpoints, and this is
    // the channel obs frames already use.
    for d in data {
        match d {
            oxdive_core::computer::OutcomeData::Image {
                data_url,
                width,
                height,
            } => {
                if vision {
                    parts.push(Part::image(data_url.clone()));
                } else {
                    parts.push(Part::text(format!(
                        "[screenshot] captured (PNG {width}x{height}) — frame omitted, vision off"
                    )));
                }
            }
            oxdive_core::computer::OutcomeData::Point { x, y } => {
                parts.push(Part::text(format!("[cursor-position] x={x}, y={y}")));
            }
            oxdive_core::computer::OutcomeData::Text(t) => {
                parts.push(Part::text(t.clone()));
            }
        }
    }
    ChatMessage::user_parts(parts)
}

fn ax_text(ax: &AxTree) -> String {
    serde_json::to_string(ax).unwrap_or_else(|_| "{}".into())
}

/// What `handle_assistant` decided for the round.
enum AssistOutcome {
    /// Turn settled (events already emitted).
    Done,
    /// JsonPrompt parse failed — a corrective user message was appended
    /// to history; the round must re-post once.
    Correct,
}

/// One completion round-trip: request → stream/non-stream decode →
/// events + history update. Runs as a spawned task. A JsonPrompt-mode
/// parse failure gets one corrective retry per spec AC4, then errors.
async fn round_trip(
    shared: Arc<Mutex<Shared>>,
    http: reqwest::Client,
    cfg: Arc<CompatCfg>,
    mode: Mode,
    streaming: Arc<AtomicBool>,
    tx: mpsc::Sender<Event>,
) {
    let mut corrections = 0;
    loop {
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
        }
        if !resp.status().is_success() {
            let code = resp.status();
            let body = resp.text().await.unwrap_or_default();
            CompatSession::emit(&tx, Event::Error(format!("HTTP {code}: {body}"))).await;
            return;
        }

        // Decide stream vs not by the RESPONSE content-type, not the
        // request flag — a server that ignores `stream:true` returns
        // JSON and must be decoded as a normal response.
        let is_sse = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.starts_with("text/event-stream"))
            .unwrap_or(false);
        let outcome = if want_stream && is_sse {
            finish_streaming(resp, shared.clone(), mode, tx.clone()).await
        } else {
            finish_non_streaming(resp, shared.clone(), mode, tx.clone()).await
        };
        match outcome {
            AssistOutcome::Done => return,
            AssistOutcome::Correct => {
                corrections += 1;
                if corrections > 1 {
                    CompatSession::emit(
                        &tx,
                        Event::Error("model emitted unparseable actions twice".into()),
                    )
                    .await;
                    return;
                }
            }
        }
    }
}

async fn finish_non_streaming(
    resp: reqwest::Response,
    shared: Arc<Mutex<Shared>>,
    mode: Mode,
    tx: mpsc::Sender<Event>,
) -> AssistOutcome {
    let parsed: std::result::Result<ChatResponse, _> = resp.json().await;
    match parsed {
        Ok(r) => match r.choices.into_iter().next() {
            Some(c) => handle_assistant(c.message, shared, mode, tx, false).await,
            None => {
                CompatSession::emit(&tx, Event::Error("empty choices".into())).await;
                AssistOutcome::Done
            }
        },
        Err(e) => {
            CompatSession::emit(&tx, Event::Error(format!("bad response JSON: {e}"))).await;
            AssistOutcome::Done
        }
    }
}

async fn finish_streaming(
    resp: reqwest::Response,
    shared: Arc<Mutex<Shared>>,
    mode: Mode,
    tx: mpsc::Sender<Event>,
) -> AssistOutcome {
    let mut dec = SseDecoder::new();
    let mut asm = DeltaAssembler::default();
    let mut stream = resp.bytes_stream();
    let mut saw_done = false;
    let mut produced = false;
    while let Some(item) = stream.next().await {
        let Ok(bytes) = item else { break };
        for ev in dec.feed(&bytes) {
            match ev {
                SseEvent::Chunk(chunk) => {
                    produced = true;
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
    if !saw_done && !produced {
        // Stream truncated or empty — silent would hang the caller.
        CompatSession::emit(&tx, Event::Error("stream ended without data".into())).await;
        return AssistOutcome::Done;
    }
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
    handle_assistant(msg, shared, mode, tx, true).await
}

/// Assistant message → history + events. Shared by stream/non-stream.
/// `streamed` = content deltas were already emitted per-chunk (don't
/// re-emit the assembled text).
async fn handle_assistant(
    msg: AssistantMessage,
    shared: Arc<Mutex<Shared>>,
    mode: Mode,
    tx: mpsc::Sender<Event>,
    streamed: bool,
) -> AssistOutcome {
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
                        // One corrective retry before erroring (spec AC4).
                        let mut sh = shared.lock().await;
                        sh.messages.push(ChatMessage::user(format!(
                            "That was not valid action JSON: {e}. Reply with \
                             EXACTLY one JSON array — no prose, no fences."
                        )));
                        return AssistOutcome::Correct;
                    }
                    None => {
                        // plain text — surface as chunk + status listening
                        if !streamed {
                            CompatSession::emit(&tx, Event::Chunk(content)).await;
                        }
                        CompatSession::emit(&tx, Event::Status(SessionStatus::Listening)).await;
                    }
                }
            } else if let Some(c) = &msg.content {
                if !c.is_empty() && !streamed {
                    CompatSession::emit(&tx, Event::Chunk(c.clone())).await;
                }
                CompatSession::emit(&tx, Event::Status(SessionStatus::Listening)).await;
            }
        }
    }
    AssistOutcome::Done
}
