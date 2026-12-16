//! macOS substrate — one [`MacComputer`], four optional legs
//! (capture/input/input-events/ax), mirroring the Linux/Windows shape
//! (`macos-scope` ADR). Legs probe their TCC grant at construction and
//! lower capability flags instead of erroring (`macos-permissions`).
//!
//! Legs: xcap capture (ScreenCaptureKit), shared `enigo_input`
//! (CGEvent), shared `RdevInputEvents` (CGEventTap), xa11y AX
//! (`macos-ax-leg` ADR). Floor: macOS 14.

mod ax;
mod capture;

use async_trait::async_trait;
use oxdive_core::Result;
use oxdive_core::action::ActionBatch;
use oxdive_core::computer::{Computer, ComputerCaps, Frame, Observation, ObserveHint, Outcome};
use tokio::sync::Mutex;

use super::{
    ActuationLog, Ax, Capture, GrantStatus, Input, InputEvent, InputEvents, caps_for_grants,
    outcome, resolve_action,
};

/// The macOS `Computer` — legs are `Option`; a leg whose TCC grant is
/// absent lowers its capability flag rather than erroring.
pub struct MacComputer {
    capture: Option<Box<dyn Capture>>,
    input: Option<Box<dyn Input>>,
    events: Option<Box<dyn InputEvents>>,
    ax: Option<Box<dyn Ax>>,
    grants: GrantStatus,
    /// Last frame per display for bbox diffing (`frame-diff` ADR).
    last_frames: Mutex<Vec<Frame>>,
}

impl Default for MacComputer {
    fn default() -> Self {
        Self::new()
    }
}

impl MacComputer {
    /// Probe real TCC grants then construct available legs.
    pub fn new() -> Self {
        Self::new_with_grants(probe_grants())
    }

    /// Single session kind — `detect` exists for API symmetry with
    /// `LinuxComputer::detect`/`WindowsComputer::detect`.
    pub fn detect() -> Self {
        Self::new()
    }

    /// Construct legs for an explicit grant triple — the hermetic seam
    /// (`macos-permissions` ADR): tests pass synthetic grants, `new()`
    /// reads the real ones.
    pub fn new_with_grants(grants: GrantStatus) -> Self {
        let capture: Option<Box<dyn Capture>> = if grants.screen_recording {
            match capture::MacCapture::new() {
                Ok(c) => Some(Box::new(c)),
                Err(e) => {
                    tracing::warn!("capture leg unavailable: {e}");
                    None
                }
            }
        } else {
            None
        };
        let actuation = ActuationLog::new();
        // CGEvent posts fail silently without Accessibility — gate both
        // input directions on the one grant (substrate digest item 2).
        let input: Option<Box<dyn Input>> = if grants.accessibility {
            match super::enigo_input::EnigoInput::new(enigo::Settings::default(), actuation.clone())
            {
                Ok(i) => Some(Box::new(i)),
                Err(e) => {
                    tracing::warn!("enigo input leg unavailable: {e}");
                    None
                }
            }
        } else {
            None
        };
        let events: Option<Box<dyn InputEvents>> = if grants.input_monitoring {
            match super::rdev_events::RdevInputEvents::new_macos(actuation) {
                Ok(h) => Some(Box::new(h)),
                Err(e) => {
                    tracing::warn!("input-events leg unavailable: {e}");
                    None
                }
            }
        } else {
            None
        };
        let ax: Option<Box<dyn Ax>> = if grants.accessibility {
            match ax::Xa11yAx::new() {
                Ok(a) => Some(Box::new(a)),
                Err(e) => {
                    tracing::warn!("ax leg unavailable: {e}");
                    None
                }
            }
        } else {
            None
        };
        Self {
            capture,
            input,
            events,
            ax,
            grants,
            last_frames: Mutex::new(Vec::new()),
        }
    }

    /// The probed TCC grant triple (`macos-permissions` ADR) — the
    /// bar's permission hint and WI-15's walkthrough read this.
    pub fn probe(&self) -> GrantStatus {
        self.grants
    }

    /// Stream of global input events (chords + takeover activity),
    /// when the leg exists.
    pub fn input_events(&self) -> Option<Result<tokio::sync::mpsc::Receiver<InputEvent>>> {
        self.events.as_ref().map(|h| h.listen())
    }

    /// Current pointer position in global coords.
    pub fn pointer_pos(&self) -> Option<(i32, i32)> {
        self.input.as_ref().and_then(|i| i.pointer_pos())
    }

    async fn diff_frame(&self, next: Frame) -> (Frame, Option<oxdive_core::computer::FrameDiff>) {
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

/// Read the three TCC grants (`macos-permissions` ADR). Cheap,
/// non-prompting preflights only — grant *requests* are WI-15 UX.
fn probe_grants() -> GrantStatus {
    GrantStatus {
        screen_recording: capture::screen_recording_granted(),
        // xa11y-macos's provider ctor checks AXIsProcessTrusted — the
        // constructor error doubles as the probe (macos-ax-leg ADR).
        accessibility: ax::accessibility_trusted(),
        // No direct preflight API — the InputEvents leg probes by
        // attempting CGEventTap creation at listen() time; for the
        // probe we report its construction signal.
        input_monitoring: super::rdev_events::RdevInputEvents::macos_tap_available(),
    }
}

#[async_trait]
impl Computer for MacComputer {
    async fn observe(&self, hint: ObserveHint) -> Result<Observation> {
        let displays = match &self.capture {
            Some(c) => c.displays().unwrap_or_default(),
            None => Vec::new(),
        };
        let frame = if hint.frame {
            match &self.capture {
                Some(c) => c.frame(displays.first().map(|d| d.id).unwrap_or(0)).await?,
                None => None,
            }
        } else {
            None
        };
        let frame = match frame {
            Some(f) => Some(self.diff_frame(f).await.0),
            None => None,
        };
        Ok(Observation {
            frame,
            ax: if hint.ax {
                match &self.ax {
                    Some(a) => a.tree().await.ok(),
                    None => None,
                }
            } else {
                None
            },
            displays,
        })
    }

    async fn act(&self, batch: &ActionBatch) -> Result<Vec<Outcome>> {
        let displays = match &self.capture {
            Some(c) => c.displays().unwrap_or_default(),
            None => Vec::new(),
        };
        let mut outcomes = Vec::with_capacity(batch.actions.len());
        for (i, action) in batch.actions.iter().enumerate() {
            let resolved = resolve_action(self.ax.as_deref(), action, &displays).await;
            let r = match (&self.input, resolved) {
                (_, Err(e)) => Err(e),
                (None, _) => Err(oxdive_core::Error::Unsupported(
                    "input leg unavailable (Accessibility not granted)".into(),
                )),
                (Some(input), Ok(a)) => input.act(&a).await,
            };
            let diff = match (&r, &self.capture) {
                (Ok(()), Some(c)) => {
                    match c.frame(displays.first().map(|d| d.id).unwrap_or(0)).await {
                        Ok(Some(f)) => self.diff_frame(f).await.1,
                        _ => None,
                    }
                }
                _ => None,
            };
            outcomes.push(outcome(i, r, diff));
        }
        Ok(outcomes)
    }

    fn capabilities(&self) -> ComputerCaps {
        caps_for_grants(self.grants)
    }
}

#[cfg(test)]
mod tests {
    //! TCC-aware gated tests (`macos-verification` ADR): on CI the
    //! grants are absent — these assert the spec'd caps-false degrade.
    //! Live-path legs (real SCK/CGEvent/AX) stay gated-unverified until
    //! a granted host runs them.
    use super::*;

    fn display_gate() -> bool {
        std::env::var_os("OXDIVE_TEST_DISPLAY").is_some()
    }

    #[test]
    fn new_with_no_grants_reports_only_overlay() {
        let c = MacComputer::new_with_grants(GrantStatus::default());
        let caps = c.capabilities();
        assert!(
            !caps.capture
                && !caps.ax
                && !caps.input_pointer
                && !caps.input_keyboard
                && !caps.global_hotkey
        );
        assert!(caps.overlay);
        assert!(c.probe() == GrantStatus::default());
    }

    #[test]
    fn new_with_grants_fills_caps() {
        let c = MacComputer::new_with_grants(GrantStatus {
            screen_recording: true,
            accessibility: true,
            input_monitoring: true,
        });
        // legs may still fail to construct on a headless/ungranted
        // host — grants claim intent, caps must reflect grants.
        let caps = c.capabilities();
        assert!(caps.capture && caps.ax && caps.input_pointer && caps.global_hotkey);
    }

    #[test]
    #[ignore = "real host probe — OXDIVE_TEST_DISPLAY=1"]
    fn probe_reports_grant_triple() {
        if !display_gate() {
            return;
        }
        let c = MacComputer::new();
        let g = c.probe();
        // CI: all false expected (SIP blocks grants). A granted host
        // may report any combination — assert the struct is coherent,
        // not the values.
        let _ = (g.screen_recording, g.accessibility, g.input_monitoring);
        let caps = c.capabilities();
        assert_eq!(caps.capture, g.screen_recording);
        assert_eq!(caps.ax, g.accessibility);
        assert_eq!(caps.global_hotkey, g.input_monitoring);
        assert!(caps.overlay);
    }
}
