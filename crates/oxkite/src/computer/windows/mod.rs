//! Windows substrate — one [`WindowsComputer`], four optional legs
//! (capture/input/input-events/ax), mirroring the Linux shape
//! (`windows-scope` ADR). One session kind — no probing; `detect()` is
//! just `new()`.
//!
//! Legs: xcap capture (DXGI/GDI), enigo SendInput, shared
//! `RdevInputEvents`, UIA via `uiautomation` on a worker thread
//! (`windows-ax-leg` ADR).

mod capture;
mod uia;

use async_trait::async_trait;
use oxkite_core::action::ActionBatch;
use oxkite_core::computer::{
    Computer, ComputerCaps, Frame, Observation, ObserveHint, Outcome, OutcomeData,
};
use oxkite_core::{Error, Result};
use tokio::sync::Mutex;

use super::{ActuationLog, Ax, Capture, Input, InputEvent, InputEvents, outcome, resolve_action};

/// The Windows `Computer` — legs are `Option`; a leg that can't build
/// lowers its capability flag rather than erroring at construction.
pub struct WindowsComputer {
    capture: Option<Box<dyn Capture>>,
    input: Option<Box<dyn Input>>,
    events: Option<Box<dyn InputEvents>>,
    ax: Option<Box<dyn Ax>>,
    /// Last frame per display for bbox diffing (`frame-diff` ADR).
    last_frames: Mutex<Vec<Frame>>,
}

impl Default for WindowsComputer {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowsComputer {
    /// Construct whichever legs are available. Never fails on a missing
    /// leg — absent legs lower capability flags.
    pub fn new() -> Self {
        Self::detect()
    }

    /// Windows has a single session kind; `detect` exists for API
    /// symmetry with `LinuxComputer::detect`.
    pub fn detect() -> Self {
        let capture: Option<Box<dyn Capture>> = match capture::XcapCapture::new() {
            Ok(c) => Some(Box::new(c)),
            Err(e) => {
                tracing::warn!("capture leg unavailable: {e}");
                None
            }
        };
        let actuation = ActuationLog::new();
        let input: Option<Box<dyn Input>> = match enigo_input(actuation.clone()) {
            Ok(i) => Some(Box::new(i)),
            Err(e) => {
                tracing::warn!("enigo input leg unavailable: {e}");
                None
            }
        };
        let events: Option<Box<dyn InputEvents>> =
            match super::rdev_events::RdevInputEvents::new(actuation) {
                Ok(h) => Some(Box::new(h)),
                Err(e) => {
                    tracing::warn!("input-events leg unavailable: {e}");
                    None
                }
            };
        // UIA runs on its own worker thread — construction is cheap;
        // per-query failures surface at resolve/tree time.
        let ax: Option<Box<dyn Ax>> = Some(Box::new(uia::UiaAx::new()));
        Self {
            capture,
            input,
            events,
            ax,
            last_frames: Mutex::new(Vec::new()),
        }
    }

    /// Stream of global input events (chords + takeover activity),
    /// when the leg exists.
    pub fn input_events(&self) -> Option<Result<tokio::sync::mpsc::Receiver<InputEvent>>> {
        self.events.as_ref().map(|h| h.listen())
    }

    /// Current pointer position in global coords — WI-8's MCP
    /// `cursor_position` tool consumes this.
    pub fn pointer_pos(&self) -> Option<(i32, i32)> {
        self.input.as_ref().and_then(|i| i.pointer_pos())
    }

    async fn diff_frame(&self, next: Frame) -> (Frame, Option<oxkite_core::computer::FrameDiff>) {
        let mut last = self.last_frames.lock().await;
        let prev = last
            .iter()
            .find(|f| f.display_id == next.display_id)
            .cloned();
        let diff = super::diff::bbox_diff(prev.as_ref(), &next);
        match last.iter_mut().find(|f| f.display_id == next.display_id) {
            Some(slot) => *slot = next.clone(),
            None => last.push(next.clone()),
        }
        (next, diff)
    }
}

/// dwExtraInfo tag stamped on our SendInput events — today only a
/// debugging aid (rdev's LL hook can't read it); a future direct-hook
/// InputEvents impl could filter on it (`shared-rdev-inputevents` ADR).
const OXKITE_EXTRA_INFO: usize = 0x4F58_4456; // "OXDV"

/// enigo SendInput leg: PMv2 DPI awareness first — absolute coords are
/// virtualized away on scaled displays without it
/// (`windows-verification` ADR).
fn enigo_input(log: ActuationLog) -> Result<super::enigo_input::EnigoInput> {
    let _ = enigo::set_dpi_awareness(); // best-effort; failure still injects, coords may scale
    super::enigo_input::EnigoInput::new(
        enigo::Settings {
            windows_dw_extra_info: Some(OXKITE_EXTRA_INFO),
            ..Default::default()
        },
        log,
    )
}

#[async_trait]
impl Computer for WindowsComputer {
    async fn observe(&self, hint: ObserveHint) -> Result<Observation> {
        let displays = match &self.capture {
            Some(c) => c.displays().unwrap_or_default(),
            None => Vec::new(),
        };
        // WI-0018: failed channels degrade to warnings — surviving
        // channels still return. Err only when every requested
        // channel failed.
        let mut warnings = Vec::new();
        let frame = if hint.frame {
            match &self.capture {
                Some(c) => match c.frame(displays.first().map(|d| d.id).unwrap_or(0)).await {
                    Ok(f) => f,
                    Err(e) => {
                        warnings.push(format!("capture failed: {e}"));
                        None
                    }
                },
                None => None,
            }
        } else {
            None
        };
        let ax = if hint.ax {
            match &self.ax {
                Some(a) => match a.tree().await {
                    Ok(t) => Some(t),
                    Err(e) => {
                        warnings.push(format!("ax tree failed: {e}"));
                        None
                    }
                },
                None => None,
            }
        } else {
            None
        };
        // Sole-channel rule: a frame-only observe that failed errs —
        // nothing else to return.
        if hint.frame && !hint.ax && frame.is_none() && !warnings.is_empty() {
            return Err(oxkite_core::Error::Substrate(warnings[0].clone()));
        }
        let frame = match frame {
            Some(f) => Some(self.diff_frame(f).await.0),
            None => None,
        };
        Ok(Observation {
            frame,
            ax,
            displays,
            warnings,
        })
    }

    async fn act(&self, batch: &ActionBatch) -> Result<Vec<Outcome>> {
        let displays = match &self.capture {
            Some(c) => c.displays().unwrap_or_default(),
            None => Vec::new(),
        };
        let mut out = Vec::with_capacity(batch.actions.len());
        for (i, action) in batch.actions.iter().enumerate() {
            // WI-0019: perception actions are substrate-level — they
            // never reach input.act(). Each yields (result, datum).
            let (r, data) = match action {
                // Wait is substrate-level — no input leg needed.
                oxkite_core::action::Action::Wait { ms } => {
                    tokio::time::sleep(std::time::Duration::from_millis(*ms)).await;
                    (Ok(()), Some(OutcomeData::Text(format!("waited {ms}ms"))))
                }
                oxkite_core::action::Action::CursorPosition => match &self.input {
                    Some(input) => match input.pointer_pos() {
                        Some((x, y)) => (Ok(()), Some(OutcomeData::Point { x, y })),
                        _ => (
                            Err(Error::Unsupported("pointer position unavailable".into())),
                            None,
                        ),
                    },
                    None => (
                        Err(Error::Unsupported("pointer position unavailable".into())),
                        None,
                    ),
                },
                oxkite_core::action::Action::Screenshot => match &self.capture {
                    Some(c) => match c.frame(displays.first().map(|d| d.id).unwrap_or(0)).await {
                        Ok(Some(f)) => (
                            Ok(()),
                            Some(OutcomeData::Image {
                                data_url: super::frame_data_url(&f),
                                width: f.width,
                                height: f.height,
                            }),
                        ),
                        Ok(None) => (Err(Error::Unsupported("capture unavailable".into())), None),
                        Err(e) => (Err(e), None),
                    },
                    None => (Err(Error::Unsupported("capture unavailable".into())), None),
                },
                _ => (
                    match &self.input {
                        Some(input) => {
                            // Resolve targets to global-coord Points before
                            // dispatch — legs receive already-resolved coords.
                            match resolve_action(self.ax.as_deref(), &displays, action).await {
                                Ok(resolved) => input.act(&resolved).await,
                                Err(e) => Err(e),
                            }
                        }
                        None => Err(Error::Unsupported("no input leg".into())),
                    },
                    None,
                ),
            };
            // FrameDiff per action (frame-diff ADR): capture+delta vs
            // last-seen frame; a capture failure degrades to diff None.
            let diff = match &self.capture {
                Some(c) => match c.frame(displays.first().map(|d| d.id).unwrap_or(0)).await {
                    Ok(Some(f)) => self.diff_frame(f).await.1,
                    _ => None,
                },
                None => None,
            };
            out.push(outcome(i, r, diff, data));
            if out.last().is_some_and(|o| !o.ok) {
                break; // stop at first failure — later actions may depend on it
            }
        }
        Ok(out)
    }

    fn capabilities(&self) -> ComputerCaps {
        super::Legs {
            capture: self.capture.is_some(),
            input_pointer: self.input.is_some(),
            input_keyboard: self.input.is_some(),
            ax: self.ax.is_some(),
            overlay: true, // PopUp windows + exstyle click-through
            global_hotkey: self.events.is_some(),
        }
        .into()
    }

    /// Focused-app identity routes to the UIA leg — the only leg
    /// that can answer (`focused-app-contract` ADR).
    async fn focused_app(&self) -> Option<String> {
        self.ax.as_deref()?.focused_app().await
    }
}
