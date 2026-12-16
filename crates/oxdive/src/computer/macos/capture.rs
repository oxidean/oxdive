//! xcap-backed capture (ScreenCaptureKit) gated on the Screen
//! Recording TCC grant (`macos-permissions` ADR). The grant is probed
//! once at construction; a live-revoked grant surfaces as a capture
//! error on the next frame — per-frame failures are `Ok(None)` like
//! the portal leg.

use bytes::Bytes;
use oxdive_core::computer::{DisplayInfo, Frame, FrameFormat};
use oxdive_core::{Error, Result};

use super::super::Capture;

/// Screen Recording preflight — `CGPreflightScreenCaptureAccess`,
/// cheap and non-prompting.
pub(crate) fn screen_recording_granted() -> bool {
    core_graphics::access::ScreenCaptureAccess::default().preflight()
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
        super::super::xcap_displays().map(|ms| {
            ms.into_iter()
                .filter_map(|(i, m)| {
                    Some(DisplayInfo {
                        id: i,
                        bounds: oxdive_core::action::Rect {
                            x: m.x().ok()?,
                            y: m.y().ok()?,
                            w: m.width().ok()?,
                            h: m.height().ok()?,
                        },
                        scale: m.scale_factor().unwrap_or(1.0),
                        primary: m.is_primary().unwrap_or(false),
                    })
                })
                .collect()
        })
    }

    async fn frame(&self, display_id: u32) -> Result<Option<Frame>> {
        // Monitor holds !Send internals — enumerate + capture inside
        // the blocking thread (same as the Windows leg).
        let img = tokio::task::spawn_blocking(move || {
            super::super::xcap_displays()?
                .into_iter()
                .find(|(i, _)| *i == display_id)
                .ok_or_else(|| Error::Substrate(format!("no display {display_id}")))?
                .1
                .capture_image()
                .map_err(|e| Error::Substrate(format!("xcap capture: {e}")))
        })
        .await
        .map_err(|e| Error::Substrate(format!("capture join: {e}")))??;
        Ok(Some(Frame {
            display_id,
            width: img.width(),
            height: img.height(),
            format: FrameFormat::Rgba8,
            data: Bytes::from(img.into_raw()),
        }))
    }
}
