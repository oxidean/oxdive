//! The agent-provider SPI — one session-oriented shape serving all four
//! transports (compat tool-loop, ACP+MCP, GUI-model, Devin REST).
//! See `context/decisions/provider-spi.md` and `executor-dispatch.md`.

use async_trait::async_trait;
use tokio::sync::mpsc;

use crate::action::{Action, ActionBatch};
use crate::computer::Observation;

/// Configuration handed to [`Provider::start`].
#[derive(Debug, Clone, Default)]
pub struct SessionCfg {
    /// Adapter id ("openai-compat", "acp", "gui-model", "devin-cloud").
    pub provider_id: String,
    /// Model name, where the provider takes one.
    pub model: Option<String>,
    /// Endpoint override (OpenAI-compatible base URL, etc.).
    pub base_url: Option<String>,
    /// Provider-specific extras — adapter-defined keys.
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// A user/loop instruction sent to the session — may carry the latest
/// observation so providers don't always need a model-pull screenshot.
#[derive(Debug)]
pub struct Prompt {
    /// The instruction text.
    pub text: String,
    /// Current observation, when the loop pushes perception.
    pub observation: Option<Observation>,
    /// Results of the most recently executed batch — the loop fills
    /// this after the gate settles (`context/decisions/results-channel.md`).
    /// `None` = no pending results.
    pub results: Option<Vec<TurnResult>>,
}

/// One executed action's result, reported back to the provider. The
/// name stays transport-neutral — adapters map it to `role:"tool"`
/// messages, ACP follow-up text, or ignore it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TurnResult {
    /// Provider's call identifier (chat-completions `tool_call_id`).
    pub call_id: String,
    /// Whether the action performed.
    pub ok: bool,
    /// Error detail when `ok` is false.
    pub error: Option<String>,
    /// Short human-readable summary the provider can inline.
    pub summary: String,
    /// Pulled perception data, when batch actions produced any
    /// (WI-0019 — `screenshot`/`cursor_position`). One TurnResult
    /// covers a whole provider batch, so this is a Vec.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data: Vec<crate::computer::OutcomeData>,
}

/// Session lifecycle state surfaced to the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStatus {
    /// Session initializing.
    Starting,
    /// Idle, waiting for input or provider.
    Listening,
    /// Provider is reasoning.
    Thinking,
    /// Executing actions.
    Acting,
    /// User paused the session.
    Paused,
    /// Session ended cleanly.
    Done,
    /// Session ended on error.
    Failed,
}

/// Everything a session can emit. `ActionBatch` and `Permission` are
/// sacred — producers must never drop them under backpressure
/// (`context/decisions/executor-dispatch.md`).
#[derive(Debug)]
pub enum Event {
    /// Streaming text chunk (transcript UI).
    Chunk(String),
    /// The provider emitted actions to execute.
    ActionBatch(ActionBatch),
    /// The provider asks permission; carries the action under review so
    /// the gate UI can render it.
    Permission {
        /// The action needing review.
        action: Box<Action>,
        /// Provider-supplied rationale.
        reason: String,
    },
    /// Lifecycle transition.
    Status(SessionStatus),
    /// Provider reports completion.
    Done {
        /// Result summary.
        summary: String,
    },
    /// Unrecoverable provider error.
    Error(String),
}

/// An agent backend that opens sessions (e.g. "openai-compat", "acp").
#[async_trait]
pub trait Provider: Send + Sync {
    /// Start a session. The returned object's [`Session::take_events`]
    /// yields the bounded event stream exactly once.
    async fn start(&self, cfg: SessionCfg) -> crate::Result<Box<dyn Session>>;
}

/// A live provider session. Steering and cancel are first-class —
/// SkyDive parity requires mid-run redirect.
#[async_trait]
pub trait Session: Send {
    /// Send the initial (or next) instruction.
    async fn prompt(&self, prompt: Prompt) -> crate::Result<()>;
    /// Redirect mid-run without cancelling.
    async fn steer(&self, text: String) -> crate::Result<()>;
    /// Stop the session (Esc×2 path).
    async fn cancel(&self) -> crate::Result<()>;
    /// Take the bounded event receiver — callable once; subsequent calls
    /// return `None`. Bounded size + producer-side coalescing is the
    /// backpressure contract.
    fn take_events(&mut self) -> Option<mpsc::Receiver<Event>>;
}
