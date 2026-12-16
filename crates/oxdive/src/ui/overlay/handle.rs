//! `GpuiOverlay` — the `Overlay` impl as a bounded-channel sender.
//! The SessionLoop (tokio) enqueues `OverlayOp`s; the GPUI main thread
//! drains them into `OverlayScene`. Never blocks the loop.

use async_channel::TrySendError;
use async_trait::async_trait;

use oxdive_core::Result;
use oxdive_core::action::{AnnotateArgs, Target};
use oxdive_core::overlay::Overlay;

use super::scene::OverlayOp;

/// Channel capacity (ADR overlay-bridge): far above real op rates (~1/s);
/// on full, drop-oldest so a pathological provider can't stall the loop.
pub const OVERLAY_CHANNEL_CAP: usize = 256;

/// A live overlay handle. Cloneable — one per consumer, all feeding the
/// same scene.
#[derive(Clone)]
pub struct GpuiOverlay {
    tx: async_channel::Sender<OverlayOp>,
}

impl GpuiOverlay {
    /// The sender half; the receiver half is drained by the GPUI drainer.
    pub fn channel() -> (Self, async_channel::Receiver<OverlayOp>) {
        let (tx, rx) = async_channel::bounded(OVERLAY_CHANNEL_CAP);
        (Self { tx }, rx)
    }

    /// Whether the scene side is still connected (false → ops would fail).
    pub fn available(&self) -> bool {
        !self.tx.is_closed()
    }

    fn send(&self, op: OverlayOp) -> Result<()> {
        match self.tx.try_send(op) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(op)) => {
                // Drop the oldest pending op and retry once — bounded, so
                // the loop never parks on a saturated channel.
                if self.tx.force_send(op).is_err() {
                    tracing::warn!("overlay channel closed — op dropped");
                    return Err(oxdive_core::Error::Other(anyhow::anyhow!(
                        "overlay channel closed"
                    )));
                }
                tracing::warn!("overlay channel full — oldest op evicted");
                Ok(())
            }
            Err(TrySendError::Closed(_)) => Err(oxdive_core::Error::Other(anyhow::anyhow!(
                "overlay channel closed"
            ))),
        }
    }
}

#[async_trait]
impl Overlay for GpuiOverlay {
    async fn annotate(&self, args: &AnnotateArgs) -> Result<()> {
        self.send(OverlayOp::Annotate(Box::new(args.clone())))
    }

    async fn clear(&self) -> Result<()> {
        self.send(OverlayOp::Clear)
    }

    async fn emphasize(&self, target: &Target) -> Result<()> {
        self.send(OverlayOp::Emphasize(target.clone()))
    }

    async fn set_actuating(&self, target: Option<&Target>) -> Result<()> {
        self.send(OverlayOp::Indicator(target.cloned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxdive_core::action::AnnotateKind;

    fn tgt() -> Target {
        Target::Point {
            display_id: 0,
            x: 1,
            y: 2,
        }
    }

    fn args() -> AnnotateArgs {
        AnnotateArgs {
            kind: AnnotateKind::Circle,
            target: tgt(),
            ttl_ms: None,
            text: Some("x".into()),
        }
    }

    #[tokio::test]
    async fn ops_land_in_rx() {
        let (o, rx) = GpuiOverlay::channel();
        o.annotate(&args()).await.unwrap();
        o.emphasize(&tgt()).await.unwrap();
        o.clear().await.unwrap();
        assert_eq!(rx.len(), 3);
        match rx.try_recv().unwrap() {
            OverlayOp::Annotate(a) => assert_eq!(a.kind, AnnotateKind::Circle),
            _ => panic!("expected Annotate"),
        }
        assert!(matches!(rx.try_recv().unwrap(), OverlayOp::Emphasize(_)));
        assert!(matches!(rx.try_recv().unwrap(), OverlayOp::Clear));
    }

    #[tokio::test]
    async fn available_reflects_channel() {
        let (o, rx) = GpuiOverlay::channel();
        assert!(o.available());
        drop(rx);
        assert!(!o.available());
    }

    #[tokio::test]
    async fn closed_channel_errs() {
        let (o, rx) = GpuiOverlay::channel();
        drop(rx);
        assert!(o.annotate(&args()).await.is_err());
    }

    #[tokio::test]
    async fn full_channel_drops_oldest_not_block() {
        let (o, rx) = GpuiOverlay::channel();
        for _ in 0..OVERLAY_CHANNEL_CAP + 5 {
            o.clear().await.unwrap();
        }
        assert_eq!(rx.len(), OVERLAY_CHANNEL_CAP);
        // The newest op still lands (force_send evicts oldest).
        o.annotate(&args()).await.unwrap();
        let mut last = None;
        while let Ok(op) = rx.try_recv() {
            last = Some(op);
        }
        assert!(matches!(last, Some(OverlayOp::Annotate(_))));
    }
}
