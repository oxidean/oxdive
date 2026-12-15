//! `BarUiSink` — `UiSink` over a bounded channel to the bar entity.
//! Same bridge shape as `GpuiOverlay` (overlay-bridge ADR): bounded,
//! drop-oldest, never blocks the SessionLoop. `review`/`ask` park a
//! `oneshot` the bar resolves (bar-ui-interaction ADR).

use async_channel::{Receiver, TrySendError};
use async_trait::async_trait;
use tokio::sync::oneshot;

use oxdive_core::provider::SessionStatus;
use oxdive_core::safety::ReviewRequest;

use super::state::UiOp;
use crate::session::UiSink;

/// Channel capacity — matches the overlay bridge.
pub const BAR_CHANNEL_CAP: usize = 256;

/// The session-side `UiSink` feeding the bar. Cloneable.
#[derive(Clone)]
pub struct BarUiSink {
    tx: async_channel::Sender<UiOp>,
}

impl BarUiSink {
    /// Sender + receiver pair; the receiver is drained by the bar's
    /// `cx.spawn` task.
    pub fn channel() -> (Self, Receiver<UiOp>) {
        let (tx, rx) = async_channel::bounded(BAR_CHANNEL_CAP);
        (Self { tx }, rx)
    }

    fn send(&self, op: UiOp) {
        match self.tx.try_send(op) {
            Ok(()) => {}
            Err(TrySendError::Full(op)) => {
                if self.tx.force_send(op).is_err() {
                    tracing::warn!("bar channel closed — ui op dropped");
                } else {
                    tracing::warn!("bar channel full — oldest ui op evicted");
                }
            }
            Err(TrySendError::Closed(_)) => {
                tracing::warn!("bar channel closed — ui op dropped");
            }
        }
    }
}

#[async_trait]
impl UiSink for BarUiSink {
    async fn review(&mut self, req: &ReviewRequest) -> bool {
        let (tx, rx) = oneshot::channel();
        self.send(UiOp::Review {
            index: req.index,
            resp: tx,
        });
        // Bar closed → safe deny.
        rx.await.unwrap_or(false)
    }

    async fn ask(&mut self, question: &str) -> String {
        let (tx, rx) = oneshot::channel();
        self.send(UiOp::Ask {
            question: question.to_string(),
            resp: tx,
        });
        rx.await.unwrap_or_default()
    }

    fn chunk(&mut self, text: &str) {
        self.send(UiOp::Chunk(text.to_string()));
    }

    fn status(&mut self, status: SessionStatus) {
        self.send(UiOp::Status(status));
    }

    fn warn(&mut self, msg: &str) {
        self.send(UiOp::Warn(msg.to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxdive_core::action::Action;

    fn req() -> ReviewRequest {
        ReviewRequest {
            index: 2,
            action: Action::Wait { ms: 1 },
        }
    }

    #[tokio::test]
    async fn chunk_status_warn_land() {
        let (mut sink, rx) = BarUiSink::channel();
        sink.chunk("hi");
        sink.status(SessionStatus::Thinking);
        sink.warn("careful");
        assert_eq!(rx.len(), 3);
    }

    #[tokio::test]
    async fn review_parks_until_resolved() {
        let (mut sink, rx) = BarUiSink::channel();
        let r = tokio::spawn(async move { sink.review(&req()).await });
        let op = rx.recv().await.unwrap();
        match op {
            UiOp::Review { index, resp } => {
                assert_eq!(index, 2);
                resp.send(true).unwrap();
            }
            _ => panic!("expected Review op"),
        }
        assert!(r.await.unwrap());
    }

    #[tokio::test]
    async fn ask_parks_until_answered() {
        let (mut sink, rx) = BarUiSink::channel();
        let a = tokio::spawn(async move { sink.ask("which file?").await });
        match rx.recv().await.unwrap() {
            UiOp::Ask { question, resp } => {
                assert_eq!(question, "which file?");
                resp.send("main.rs".into()).unwrap();
            }
            _ => panic!("expected Ask op"),
        }
        assert_eq!(a.await.unwrap(), "main.rs");
    }

    #[tokio::test]
    async fn closed_channel_safe_defaults() {
        let (mut sink, rx) = BarUiSink::channel();
        drop(rx);
        // send goes nowhere; review's oneshot sender drops with the op.
        assert_eq!(sink.review(&req()).await, false);
        assert_eq!(sink.ask("q").await, String::new());
    }

    #[tokio::test]
    async fn full_channel_drops_oldest() {
        let (mut sink, rx) = BarUiSink::channel();
        for _ in 0..BAR_CHANNEL_CAP + 4 {
            sink.chunk("x");
        }
        assert_eq!(rx.len(), BAR_CHANNEL_CAP);
        sink.chunk("last");
        let mut last = None;
        while let Ok(op) = rx.try_recv() {
            last = Some(op);
        }
        assert!(matches!(last, Some(UiOp::Chunk(_))));
    }
}
