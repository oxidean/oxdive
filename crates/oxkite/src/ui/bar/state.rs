//! `BarState` — the bar's pure model (bar-ui-interaction ADR). Same
//! shape as `OverlayScene`: ops applied deterministically, hermetically
//! testable, no gpui types.

use std::collections::VecDeque;

use oxkite_core::provider::SessionStatus;
use tokio::sync::oneshot;

/// Transcript cap (ADR bar-ui-interaction): drop-oldest keeps memory
/// bounded under a chatty provider.
pub const TRANSCRIPT_CAP: usize = 500;

/// Whether the bar is waiting for a prompt or driving a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarMode {
    /// No session — prompt row accepts input.
    Idle,
    /// SessionLoop running — prompt row is the `ask` input.
    Running,
}

/// Transcript line kinds — colored distinctly in the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    /// Provider transcript text.
    Agent,
    /// Non-fatal warning (degrades, drops, injection flags).
    Warn,
    /// Lifecycle/status transition.
    Status,
    /// User-originated text (submitted prompts, ask answers).
    User,
}

/// One transcript line.
#[derive(Debug, Clone)]
pub struct Line {
    pub kind: LineKind,
    pub text: String,
}

/// A parked review/ask card awaiting the user's click/answer.
pub enum Pending {
    /// Held consequential action; resolves `true` = approve.
    Review {
        index: usize,
        resp: oneshot::Sender<bool>,
    },
    /// `AskUser` question; resolves with the answer text.
    Ask {
        question: String,
        resp: oneshot::Sender<String>,
    },
}

impl std::fmt::Debug for Pending {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Pending::Review { index, .. } => write!(f, "Pending::Review({index})"),
            Pending::Ask { question, .. } => write!(f, "Pending::Ask({question:?})"),
        }
    }
}

/// Ops crossing the tokio→GPUI bridge (`BarUiSink` → bar entity).
pub enum UiOp {
    /// Transcript text from the provider.
    Chunk(String),
    /// Session lifecycle transition.
    Status(SessionStatus),
    /// Non-fatal warning.
    Warn(String),
    /// Held consequential action — bar resolves the oneshot.
    Review {
        index: usize,
        resp: oneshot::Sender<bool>,
    },
    /// `AskUser` question — bar resolves the oneshot with the answer.
    Ask {
        question: String,
        resp: oneshot::Sender<String>,
    },
}

impl std::fmt::Debug for UiOp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UiOp::Chunk(t) => write!(f, "UiOp::Chunk({t:?})"),
            UiOp::Status(s) => write!(f, "UiOp::Status({s:?})"),
            UiOp::Warn(m) => write!(f, "UiOp::Warn({m:?})"),
            UiOp::Review { index, .. } => write!(f, "UiOp::Review({index})"),
            UiOp::Ask { question, .. } => write!(f, "UiOp::Ask({question:?})"),
        }
    }
}

/// The bar's model — owned by the bar entity, projected by the view.
#[derive(Debug)]
pub struct BarState {
    pub mode: BarMode,
    pub transcript: VecDeque<Line>,
    pub status: SessionStatus,
    pub pending: Option<Pending>,
    /// Mic capture active (WI-0012) — renders a 🎙 chip in the header.
    pub mic_active: bool,
}

impl Default for BarState {
    fn default() -> Self {
        Self {
            mode: BarMode::Idle,
            transcript: VecDeque::new(),
            status: SessionStatus::Listening,
            pending: None,
            mic_active: false,
        }
    }
}

impl BarState {
    /// Apply one op — deterministic, display-free.
    pub fn apply(&mut self, op: UiOp) {
        match op {
            UiOp::Chunk(text) => self.push(LineKind::Agent, text),
            UiOp::Status(status) => {
                self.status = status;
                self.mode = match status {
                    SessionStatus::Done | SessionStatus::Failed => BarMode::Idle,
                    _ => BarMode::Running,
                };
                self.push(LineKind::Status, format!("{status:?}"));
            }
            UiOp::Warn(msg) => self.push(LineKind::Warn, msg),
            UiOp::Review { index, resp } => {
                if self.pending.is_some() {
                    // Only one card at a time — a second held action
                    // while a card is live gets a safe deny.
                    let _ = resp.send(false);
                } else {
                    self.pending = Some(Pending::Review { index, resp });
                }
            }
            UiOp::Ask { question, resp } => {
                if self.pending.is_some() {
                    let _ = resp.send(String::new());
                } else {
                    self.pending = Some(Pending::Ask { question, resp });
                }
            }
        }
    }

    /// The user answered a prompt submit while a session runs — feeds
    /// `Ask` cards; returns false if none pending (caller should treat
    /// it as a steer/new prompt).
    pub fn resolve_ask(&mut self, answer: String) -> bool {
        match self.pending.take() {
            Some(Pending::Ask { resp, .. }) => {
                let _ = resp.send(answer);
                true
            }
            other => {
                self.pending = other;
                false
            }
        }
    }

    /// Approve/deny a live `Review` card; returns false if none.
    pub fn resolve_review(&mut self, approve: bool) -> bool {
        match self.pending.take() {
            Some(Pending::Review { resp, .. }) => {
                let _ = resp.send(approve);
                true
            }
            other => {
                self.pending = other;
                false
            }
        }
    }

    /// Session ended — drop any unanswered card (its sender fails the
    /// parked await → safe defaults on the sink side).
    pub fn session_ended(&mut self) {
        self.mode = BarMode::Idle;
        self.pending = None;
    }

    /// The user submitted a prompt — record it and mark Running.
    pub fn user_submit(&mut self, text: &str) {
        self.mode = BarMode::Running;
        self.push(LineKind::User, format!("› {text}"));
    }

    /// A voice transcript submitted (WI-0012) — the 🎙 marker is
    /// already inside `text` (it rides the steer for the journal).
    pub fn voice_submit(&mut self, text: &str) {
        self.mode = BarMode::Running;
        self.push(LineKind::User, text.to_string());
    }

    /// A shell-originated notice (not a provider warn).
    pub fn warn_line(&mut self, text: &str) {
        self.push(LineKind::Warn, text.to_string());
    }

    fn push(&mut self, kind: LineKind, text: String) {
        if self.transcript.len() >= TRANSCRIPT_CAP {
            self.transcript.pop_front();
        }
        self.transcript.push_back(Line { kind, text });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_appends_transcript() {
        let mut s = BarState::default();
        s.apply(UiOp::Chunk("hello".into()));
        s.apply(UiOp::Chunk("world".into()));
        assert_eq!(s.transcript.len(), 2);
        assert_eq!(s.transcript[0].text, "hello");
        assert_eq!(s.transcript[1].kind, LineKind::Agent);
    }

    #[test]
    fn transcript_caps_drop_oldest() {
        let mut s = BarState::default();
        for i in 0..TRANSCRIPT_CAP + 10 {
            s.apply(UiOp::Chunk(format!("line {i}")));
        }
        assert_eq!(s.transcript.len(), TRANSCRIPT_CAP);
        assert_eq!(s.transcript[0].text, format!("line {}", 10));
    }

    #[test]
    fn status_moves_mode_and_logs() {
        let mut s = BarState::default();
        s.apply(UiOp::Status(SessionStatus::Thinking));
        assert_eq!(s.mode, BarMode::Running);
        s.apply(UiOp::Status(SessionStatus::Done));
        assert_eq!(s.mode, BarMode::Idle);
        assert!(
            s.transcript
                .iter()
                .any(|l| l.kind == LineKind::Status && l.text == "Done")
        );
    }

    #[test]
    fn warn_lands_as_warn_line() {
        let mut s = BarState::default();
        s.apply(UiOp::Warn("degraded".into()));
        assert_eq!(s.transcript[0].kind, LineKind::Warn);
    }

    #[tokio::test]
    async fn review_resolves_via_oneshot() {
        let mut s = BarState::default();
        let (tx, rx) = oneshot::channel();
        s.apply(UiOp::Review { index: 3, resp: tx });
        assert!(matches!(s.pending, Some(Pending::Review { .. })));
        assert!(s.resolve_review(true));
        assert!(rx.await.unwrap());
        assert!(s.pending.is_none());
    }

    #[tokio::test]
    async fn ask_resolves_via_oneshot() {
        let mut s = BarState::default();
        let (tx, rx) = oneshot::channel();
        s.apply(UiOp::Ask {
            question: "which?".into(),
            resp: tx,
        });
        assert!(s.resolve_ask("the first".into()));
        assert_eq!(rx.await.unwrap(), "the first");
    }

    #[tokio::test]
    async fn second_pending_gets_safe_default() {
        let mut s = BarState::default();
        let (tx1, rx1) = oneshot::channel();
        let (tx2, rx2) = oneshot::channel::<bool>();
        s.apply(UiOp::Review {
            index: 0,
            resp: tx1,
        });
        s.apply(UiOp::Review {
            index: 1,
            resp: tx2,
        });
        // Second review while a card is live → immediate deny.
        assert!(!rx2.await.unwrap());
        s.resolve_review(true);
        assert!(rx1.await.unwrap());
    }

    #[test]
    fn resolve_without_pending_is_false() {
        let mut s = BarState::default();
        assert!(!s.resolve_review(true));
        assert!(!s.resolve_ask("x".into()));
    }

    #[tokio::test]
    async fn session_ended_drops_card() {
        let mut s = BarState::default();
        let (tx, rx) = oneshot::channel::<bool>();
        s.apply(UiOp::Review { index: 0, resp: tx });
        s.session_ended();
        assert!(s.pending.is_none());
        assert_eq!(s.mode, BarMode::Idle);
        // Dropped sender → the parked await fails → sink returns false.
        assert!(rx.await.is_err());
    }
}
