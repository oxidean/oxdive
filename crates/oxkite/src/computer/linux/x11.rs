//! X11 legs: xcap capture (also covers Wayland via xcap's portal path —
//! one leg, xcap picks internally) and enigo input constructors (the
//! actuation core lives in `super::enigo_input`, shared with Windows).

use bytes::Bytes;
use oxkite_core::computer::{DisplayInfo, Frame, FrameFormat};
use oxkite_core::{Error, Result};

use super::super::{ActuationLog, Capture};
use super::detect::SessionProbe;
use crate::computer::enigo_input::EnigoInput;

/// xcap-backed capture — used on both session kinds (xcap internally
/// selects xcb on X11 and the ashpd portal on Wayland).
pub struct XcapCapture;

impl XcapCapture {
    /// Construction only fails on hard xcap errors; per-call failures
    /// (portal consent pending) surface as `Ok(None)` frames.
    pub fn new(_probe: &SessionProbe) -> Result<Self> {
        Ok(Self)
    }
}

#[async_trait::async_trait]
impl Capture for XcapCapture {
    fn displays(&self) -> Result<Vec<DisplayInfo>> {
        Ok(super::super::xcap_displays()?
            .iter()
            .filter_map(|(i, m)| super::super::monitor_display_info(*i, m))
            .collect())
    }

    async fn frame(&self, display_id: u32) -> Result<Option<Frame>> {
        let monitor = super::super::xcap_displays()?
            .into_iter()
            .find(|(i, _)| *i == display_id)
            .map(|(_, m)| m);
        let Some(monitor) = monitor else {
            return Err(Error::Substrate(format!("no display {display_id}")));
        };
        // xcap capture blocks on X11 round-trips / portal I/O.
        let img = tokio::task::spawn_blocking(move || super::super::xcap_capture(&monitor))
            .await
            .map_err(|e| Error::Substrate(format!("capture join: {e}")))??;
        Ok(Some(Frame {
            display_id,
            width: img.width(),
            height: img.height(),
            format: FrameFormat::Rgba,
            data: Bytes::from(img.into_raw()),
        }))
    }
}

/// enigo x11rb input (XTest) — `Enigo::new` fails without an X display
/// → leg stays absent.
pub fn x11_input(log: ActuationLog) -> Result<EnigoInput> {
    EnigoInput::new(
        enigo::Settings {
            linux_delay: 2,
            ..Default::default()
        },
        log,
    )
}

/// Wayland variant — steers enigo onto its `wayland` backend (wlr
/// virtual-pointer/keyboard). Used by the wlroots leg.
pub fn wayland_input(log: ActuationLog) -> Result<EnigoInput> {
    EnigoInput::new(
        enigo::Settings {
            wayland_display: std::env::var("WAYLAND_DISPLAY").ok(),
            linux_delay: 2,
            ..Default::default()
        },
        log,
    )
}
