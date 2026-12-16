//! wlroots input leg — enigo's `wayland` backend (wlr virtual-pointer/
//! keyboard) for Sway-class compositors (`wayland-legs` ADR). On
//! GNOME/KDE, [`super::portal::PortalInput`] is the fallback.

use oxdive_core::Result;

use super::super::{ActuationLog, Input};
use super::detect::{Compositor, SessionProbe};
use super::portal::PortalInput;

/// Pick the Wayland input leg for the probed compositor. `log` is
/// the shared actuation record (unused on portal-only paths — no raw
/// listener exists there).
pub fn pick_input(probe: &SessionProbe, log: ActuationLog) -> Option<Box<dyn Input>> {
    match probe.compositor {
        Compositor::Wlroots => WlrInput::new(log)
            .map(|i| Box::new(i) as Box<dyn Input>)
            .map_err(|e| tracing::warn!("wlr input leg unavailable: {e}"))
            .ok(),
        Compositor::Gnome | Compositor::Kde | Compositor::Other => {
            // Portal first (generic); on Other wlroots compositors the
            // wlr leg may still work — try portal, it's the documented
            // best-effort path per the ADR. No session bus = no portal.
            if !probe.has_session_bus {
                tracing::warn!("no session bus — portal input leg absent");
                return None;
            }
            PortalInput::new()
                .map(|i| Box::new(i) as Box<dyn Input>)
                .map_err(|e| tracing::warn!("portal input leg unavailable: {e}"))
                .ok()
        }
        Compositor::NotWayland => None,
    }
}

/// enigo `wayland`-feature input — the `wayland_display` setting steers
/// enigo onto the wlr backend.
pub struct WlrInput {
    inner: super::super::enigo_input::EnigoInput, // reuse the enigo-backed impl — enigo
                                                  // selects its backend from Settings
}

impl WlrInput {
    /// Fails when enigo can't init a wayland backend (no wlr protocols).
    pub fn new(log: ActuationLog) -> Result<Self> {
        Ok(Self {
            inner: super::x11::wayland_input(log)?,
        })
    }
}

#[async_trait::async_trait]
impl Input for WlrInput {
    async fn act(&self, action: &oxdive_core::action::Action) -> Result<()> {
        self.inner.act(action).await
    }

    fn pointer_pos(&self) -> Option<(i32, i32)> {
        self.inner.pointer_pos()
    }
}
