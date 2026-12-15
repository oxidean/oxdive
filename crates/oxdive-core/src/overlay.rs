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
    async fn annotate(&self, args: &AnnotateArgs) -> crate::Result<()>;
    /// Remove all annotations.
    async fn clear(&self) -> crate::Result<()>;
    /// Pulse the agent cursor at a target (attention cue, no annotation).
    async fn emphasize(&self, target: &Target) -> crate::Result<()>;
    /// Toggle the "agent is acting" indicator bound to the actuation
    /// target (`Some`) or cleared (`None`). Default no-op — optional
    /// surface added in WI-0003; `NullOverlay`/`FakeOverlay` may skip it.
    async fn set_actuating(&self, _target: Option<&Target>) -> crate::Result<()> {
        Ok(())
    }
}
