//! The annotation surface contract — the real implementation lands in
//! WI-0003; the executor routes `Annotate`/`ClearAnnotations`/
//! `PointerEmphasis` here so providers never see a second protocol.

use async_trait::async_trait;

use crate::action::{AnnotateArgs, Target};

/// The overlay subsystem surface. WI-0003 implements it per OS backend;
/// `fake::FakeOverlay` (`test-support`) is the test seam.
#[async_trait]
pub trait Overlay: Send + Sync {
    /// Draw an annotation per the args (shape, target, ttl, text).
    async fn annotate(&self, args: &AnnotateArgs) -> anyhow::Result<()>;
    /// Remove all annotations.
    async fn clear(&self) -> anyhow::Result<()>;
    /// Pulse the agent cursor at a target (attention cue, no annotation).
    async fn emphasize(&self, target: &Target) -> anyhow::Result<()>;
}
