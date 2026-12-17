//! GPUI surface — the floating bar (WI-0004) and annotation overlay
//! (WI-0003) live here. Kept behind this module boundary so the rest of
//! the app never sees a `gpui` type (see `decisions/language-and-ui.md`).

pub mod bar;
pub mod overlay;

/// Interim `Overlay` — no-op until WI-0003 lands the real surface.
/// Lets the executor route annotate/emphasis ops today (they return
/// Ok and drop the op; the session notes it via caps.overlay=false
/// in practice).
pub struct NullOverlay;

#[async_trait::async_trait]
impl oxkite_core::overlay::Overlay for NullOverlay {
    async fn annotate(&self, _args: &oxkite_core::action::AnnotateArgs) -> oxkite_core::Result<()> {
        Ok(())
    }
    async fn clear(&self) -> oxkite_core::Result<()> {
        Ok(())
    }
    async fn emphasize(&self, _target: &oxkite_core::action::Target) -> oxkite_core::Result<()> {
        Ok(())
    }
}
