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
use oxkite_core::Result;
use oxkite_core::action::ActionBatch;
use oxkite_core::computer::{
    Computer, ComputerCaps, Frame, Observation, ObserveHint, Outcome, OutcomeData,
};
use tokio::sync::Mutex;

use super::{
    ActuationLog, Ax, Capture, GrantStatus, Input, InputEvent, InputEvents, outcome, resolve_action,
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

/// Read the three TCC grants (`macos-permissions` ADR). Cheap,
/// non-prompting preflights only — grant *requests* are WI-15 UX.
pub(crate) fn probe_grants() -> GrantStatus {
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
                // Spec contract 2 (WI-0014): the ungranted-capture grant
                // context stays loud — as a warning when AX also
                // survives, as Err when frame is the sole channel.
                None if hint.ax => {
                    warnings.push(
                        "frame unavailable — Screen Recording permission not granted (System Settings → Privacy & Security → Screen Recording)"
                            .into(),
                    );
                    None
                }
                None => {
                    return Err(oxkite_core::Error::Unsupported(
                        "frame unavailable — Screen Recording permission not granted (System Settings → Privacy & Security → Screen Recording)"
                            .into(),
                    ));
                }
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
        let mut outcomes = Vec::with_capacity(batch.actions.len());
        for (i, action) in batch.actions.iter().enumerate() {
            // WI-0019: perception actions are substrate-level — they
            // never reach input.act(). Each yields (result, datum).
            let (r, data) = match action {
                oxkite_core::action::Action::CursorPosition => match &self.input {
                    Some(input) => match input.pointer_pos() {
                        Some((x, y)) => (Ok(()), Some(OutcomeData::Point { x, y })),
                        _ => (
                            Err(oxkite_core::Error::Unsupported(
                                "pointer position unavailable".into(),
                            )),
                            None,
                        ),
                    },
                    None => (
                        Err(oxkite_core::Error::Unsupported(
                            "pointer position unavailable".into(),
                        )),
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
                        Ok(None) => (
                            Err(oxkite_core::Error::Unsupported(
                                "capture unavailable".into(),
                            )),
                            None,
                        ),
                        Err(e) => (Err(e), None),
                    },
                    None => (
                        Err(oxkite_core::Error::Unsupported(
                            "capture unavailable".into(),
                        )),
                        None,
                    ),
                },
                _ => {
                    let resolved = resolve_action(self.ax.as_deref(), &displays, action).await;
                    (
                        match (&self.input, resolved) {
                            (_, Err(e)) => Err(e),
                            (None, _) => Err(oxkite_core::Error::Unsupported(
                                "input leg unavailable (Accessibility not granted)".into(),
                            )),
                            (Some(input), Ok(a)) => input.act(&a).await,
                        },
                        None,
                    )
                }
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
            outcomes.push(outcome(i, r, diff, data));
        }
        Ok(outcomes)
    }

    fn capabilities(&self) -> ComputerCaps {
        // Leg-presence caps, same contract as linux/windows — a grant
        // can be present while the leg still fails to construct.
        ComputerCaps {
            capture: self.capture.is_some(),
            input_pointer: self.input.is_some(),
            input_keyboard: self.input.is_some(),
            ax: self.ax.is_some(),
            overlay: true,
            global_hotkey: self.events.is_some(),
        }
    }

    /// Focused-app identity routes to the AX leg — the only leg that
    /// can answer (`focused-app-contract` ADR).
    async fn focused_app(&self) -> Option<String> {
        self.ax.as_deref()?.focused_app().await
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
        std::env::var_os("OXKITE_TEST_DISPLAY").is_some()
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
    fn new_with_grants_caps_reflect_leg_presence() {
        // Claimed grants make legs ATTEMPT construction — on an
        // ungranted CI host they may still fail; caps must report
        // which legs actually exist, not which were claimed.
        let c = MacComputer::new_with_grants(GrantStatus {
            screen_recording: true,
            accessibility: true,
            input_monitoring: true,
        });
        let caps = c.capabilities();
        assert_eq!(caps.capture, c.capture.is_some());
        assert_eq!(caps.ax, c.ax.is_some());
        assert_eq!(caps.input_pointer, c.input.is_some());
        assert_eq!(caps.input_keyboard, c.input.is_some());
        assert_eq!(caps.global_hotkey, c.events.is_some());
        assert!(caps.overlay);
    }

    #[test]
    #[ignore = "real host probe — OXKITE_TEST_DISPLAY=1"]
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
        // caps = leg presence, which implies its grant but not vice
        // versa — a granted leg may still fail to construct.
        assert_eq!(caps.capture, c.capture.is_some());
        assert_eq!(caps.ax, c.ax.is_some());
        assert_eq!(caps.global_hotkey, c.events.is_some());
        assert!(caps.overlay);
    }
}
