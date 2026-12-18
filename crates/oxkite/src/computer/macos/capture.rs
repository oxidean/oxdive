//! xcap-backed capture (ScreenCaptureKit) gated on the Screen
//! Recording TCC grant (`macos-permissions` ADR). The grant is probed
//! once at construction; a live-revoked grant surfaces as a capture
//! error on the next frame — per-frame failures are `Ok(None)` like
//! the portal leg.

use bytes::Bytes;
use oxkite_core::computer::{DisplayInfo, Frame, FrameFormat};
use oxkite_core::{Error, Result};

use super::super::Capture;

/// Screen Recording preflight — `CGPreflightScreenCaptureAccess`,
/// cheap and non-prompting.
pub(crate) fn screen_recording_granted() -> bool {
    core_graphics::access::ScreenCaptureAccess.preflight()
}

/// xcap-backed capture for all monitors. Construction requires the
/// Screen Recording grant — callers gate on `screen_recording_granted`.
pub struct MacCapture;

impl MacCapture {
    pub fn new() -> Result<Self> {
        if !screen_recording_granted() {
            return Err(Error::Unsupported(
                "Screen Recording not granted (System Settings → Privacy & Security)".into(),
            ));
        }
        Ok(Self)
    }
}

#[async_trait::async_trait]
impl Capture for MacCapture {
    fn displays(&self) -> Result<Vec<DisplayInfo>> {
        Ok(super::super::xcap_displays()?
            .iter()
            .filter_map(|(i, m)| super::super::monitor_display_info(*i, m))
            .collect())
    }

    async fn frame(&self, display_id: u32) -> Result<Option<Frame>> {
        // Monitor holds !Send internals — enumerate + capture inside
        // the blocking thread (same as the Windows leg).
        let img = tokio::task::spawn_blocking(move || {
            let monitor = super::super::xcap_displays()?
                .into_iter()
                .find(|(i, _)| *i == display_id)
                .ok_or_else(|| Error::Substrate(format!("no display {display_id}")))?
                .1;
            super::super::xcap_capture(&monitor)
        })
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
