//! wlroots input leg — enigo's `wayland` backend (wlr virtual-pointer/
//! keyboard) for Sway-class compositors (`wayland-legs` ADR). On
//! GNOME/KDE, [`super::portal::PortalInput`] is the fallback.

use oxdive_core::Result;

use super::super::{ActuationLog, Input};
use super::detect::{Compositor, SessionProbe};
use super::portal::PortalInput;

/// Input-leg candidates in try order (`wayland-leg-ladder` ADR).
/// Portal legs never report `pointer_pos` — RemoteDesktop has no
/// pointer-position query; that's a platform limit, not a defect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputLeg {
    /// enigo wayland backend (wlr virtual-pointer/keyboard).
    Wlr,
    /// XDG RemoteDesktop portal — needs a session bus.
    Portal,
}

/// Which legs to try for (compositor, bus), in order — pure table so
/// the matrix is hermetically testable. Portal always requires a bus;
/// unknown compositors may still carry wlr protocols (niri, river…),
/// so `Other` tries wlr first.
pub fn input_ladder(compositor: Compositor, has_bus: bool) -> &'static [InputLeg] {
    const WLR: &[InputLeg] = &[InputLeg::Wlr];
    const WLR_PORTAL: &[InputLeg] = &[InputLeg::Wlr, InputLeg::Portal];
    const PORTAL: &[InputLeg] = &[InputLeg::Portal];
    const NONE: &[InputLeg] = &[];
    match (compositor, has_bus) {
        (Compositor::Wlroots, true) | (Compositor::Other, true) => WLR_PORTAL,
        (Compositor::Wlroots, false) | (Compositor::Other, false) => WLR,
        (Compositor::Gnome, true) | (Compositor::Kde, true) => PORTAL,
        _ => NONE,
    }
}

/// Pick the Wayland input leg for the probed compositor. `log` is
/// the shared actuation record (unused on portal-only paths — no raw
/// listener exists there).
pub fn pick_input(probe: &SessionProbe, log: ActuationLog) -> Option<Box<dyn Input>> {
    for leg in input_ladder(probe.compositor, probe.has_session_bus) {
        let built: Result<Box<dyn Input>> = match leg {
            InputLeg::Wlr => WlrInput::new(log.clone()).map(|i| Box::new(i) as _),
            InputLeg::Portal => PortalInput::new().map(|i| Box::new(i) as _),
        };
        match built {
            Ok(i) => return Some(i),
            Err(e) => tracing::warn!("{leg:?} input leg unavailable: {e}"),
        }
    }
    if matches!(
        probe.compositor,
        Compositor::Wlroots | Compositor::Gnome | Compositor::Kde | Compositor::Other
    ) && !probe.has_session_bus
        && input_ladder(probe.compositor, true).contains(&InputLeg::Portal)
    {
        tracing::warn!("no session bus — portal input leg absent");
    }
    None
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ladder_table() {
        // Wlroots: wlr first, portal fallback only with a bus.
        assert_eq!(
            input_ladder(Compositor::Wlroots, true),
            &[InputLeg::Wlr, InputLeg::Portal]
        );
        assert_eq!(input_ladder(Compositor::Wlroots, false), &[InputLeg::Wlr]);
        // GNOME/KDE: portal only, and only with a bus.
        for c in [Compositor::Gnome, Compositor::Kde] {
            assert_eq!(input_ladder(c, true), &[InputLeg::Portal]);
            assert!(input_ladder(c, false).is_empty());
        }
        // Other: wlr-first then portal — unknown wlroots-family
        // compositors (niri, river) carry wlr protocols.
        assert_eq!(
            input_ladder(Compositor::Other, true),
            &[InputLeg::Wlr, InputLeg::Portal]
        );
        assert_eq!(input_ladder(Compositor::Other, false), &[InputLeg::Wlr]);
        // X11: no wayland legs at all.
        assert!(input_ladder(Compositor::NotWayland, true).is_empty());
    }
}
