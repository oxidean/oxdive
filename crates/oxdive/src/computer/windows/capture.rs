//! xcap-backed capture — DXGI duplication with GDI fallback (xcap's
//! `wgc` feature is not enabled; DXGI covers our needs and avoids the
//! WinRT dependency).

use bytes::Bytes;
use oxdive_core::computer::{DisplayInfo, Frame, FrameFormat};
use oxdive_core::{Error, Result};

use super::super::Capture;

/// xcap-backed capture for all monitors (virtual-screen coords;
/// secondary displays may report negative origins — passed through).
pub struct XcapCapture;

impl XcapCapture {
    /// Construction only fails on hard xcap errors.
    pub fn new() -> Result<Self> {
        Ok(Self)
    }
}

#[async_trait::async_trait]
impl Capture for XcapCapture {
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
        // xcap::Monitor holds a raw HMONITOR (`*mut c_void` → !Send), so
        // enumeration + capture stay inside the blocking thread.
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
            format: FrameFormat::Rgba,
            data: Bytes::from(img.into_raw()),
        }))
    }
}
