//! xcap-backed capture — DXGI duplication with GDI fallback (xcap's
//! `wgc` feature is not enabled; DXGI covers our needs and avoids the
//! WinRT dependency).

use bytes::Bytes;
use oxkite_core::computer::{DisplayInfo, Frame, FrameFormat};
use oxkite_core::{Error, Result};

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
        Ok(super::super::xcap_displays()?
            .iter()
            .filter_map(|(i, m)| super::super::monitor_display_info(*i, m))
            .collect())
    }

    async fn frame(&self, display_id: u32) -> Result<Option<Frame>> {
        // xcap::Monitor holds a raw HMONITOR (`*mut c_void` → !Send), so
        // enumeration + capture stay inside the blocking thread.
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
