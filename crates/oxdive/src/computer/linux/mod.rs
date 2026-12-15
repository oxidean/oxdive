//! Linux substrate — one [`LinuxComputer`], four optional legs
//! (`linux-backend-org` ADR).

mod atspi;
mod detect;
mod portal;
mod wayland_wlr;
mod x11;

use detect::{SessionKind, SessionProbe};

use async_trait::async_trait;
use oxdive_core::action::ActionBatch;
use oxdive_core::computer::{Computer, ComputerCaps, Frame, Observation, ObserveHint, Outcome};
use oxdive_core::{Error, Result};
use tokio::sync::Mutex;

use super::{Ax, Capture, Hotkey, HotkeyEvent, Input, outcome, resolve_target};

/// The Linux `Computer` — legs are `Option`; missing legs degrade
/// capability flags rather than erroring at construction.
pub struct LinuxComputer {
    capture: Option<Box<dyn Capture>>,
    input: Option<Box<dyn Input>>,
    hotkey: Option<Box<dyn Hotkey>>,
    ax: Option<Box<dyn Ax>>,
    /// Last frame per display for bbox diffing (`frame-diff` ADR).
    last_frames: Mutex<Vec<Frame>>,
    probe: SessionProbe,
}

impl LinuxComputer {
    /// Probe the session and construct whichever legs are available.
    /// Never fails on a missing leg — legs are `Option`; a leg that
    /// can't build lowers its cap flag instead.
    pub fn detect() -> Self {
        Self::from_probe(detect::probe())
    }

    /// Build from an explicit probe result (tests inject probes).
    fn from_probe(probe: SessionProbe) -> Self {
        let capture: Option<Box<dyn Capture>> = match x11::XcapCapture::new(&probe) {
            Ok(c) => Some(Box::new(c)),
            Err(e) => {
                tracing::warn!("capture leg unavailable: {e}");
                None
            }
        };
        let input: Option<Box<dyn Input>> = match &probe.kind {
            SessionKind::X11 => x11::X11Input::new()
                .map(|i| Box::new(i) as Box<dyn Input>)
                .map_err(|e| tracing::warn!("x11 input leg unavailable: {e}"))
                .ok(),
            SessionKind::Wayland => wayland_wlr::pick_input(&probe),
        };
        let hotkey: Option<Box<dyn Hotkey>> = match &probe.kind {
            SessionKind::X11 => x11::RdevHotkey::new()
                .map(|h| Box::new(h) as Box<dyn Hotkey>)
                .map_err(|e| tracing::warn!("x11 hotkey leg unavailable: {e}"))
                .ok(),
            SessionKind::Wayland => portal::PortalHotkey::new()
                .map(|h| Box::new(h) as Box<dyn Hotkey>)
                .map_err(|e| tracing::warn!("portal hotkey leg unavailable: {e}"))
                .ok(),
        };
        // AT-SPI is session-agnostic (D-Bus) — lazy connect; presence of
        // the leg means "we will try", caps.ax reports bus reachability
        // at observe-time instead.
        let ax: Option<Box<dyn Ax>> = Some(Box::new(atspi::AtspiAx::new()));
        Self {
            capture,
            input,
            hotkey,
            ax,
            last_frames: Mutex::new(Vec::new()),
            probe,
        }
    }

    /// Stream of global-hotkey events, when the leg exists.
    pub fn hotkey_events(&self) -> Option<Result<tokio::sync::mpsc::Receiver<HotkeyEvent>>> {
        self.hotkey.as_ref().map(|h| h.listen())
    }

    /// Current pointer position in global coords, when the input leg can
    /// report it. WI-8's MCP `cursor_position` tool consumes this.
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

#[async_trait]
impl Computer for LinuxComputer {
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
        if let Some(f) = frame {
            let (frame, _diff) = self.diff_frame(f).await;
            return Ok(Observation {
                frame: Some(frame),
                ax: if hint.ax {
                    match &self.ax {
                        Some(a) => a.tree().await.ok(),
                        None => None,
                    }
                } else {
                    None
                },
                displays,
            });
        }
        Ok(Observation {
            frame: None,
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
        let mut out = Vec::with_capacity(batch.actions.len());
        for (i, action) in batch.actions.iter().enumerate() {
            let r = match action {
                // Wait is substrate-level — no input leg needed.
                oxdive_core::action::Action::Wait { ms } => {
                    tokio::time::sleep(std::time::Duration::from_millis(*ms)).await;
                    Ok(())
                }
                _ => match &self.input {
                    Some(input) => {
                        // Pre-resolve targets so resolution errors land
                        // on this action's outcome.
                        match pre_resolve(self.ax.as_deref(), &displays, action).await {
                            Ok(()) => input.act(action).await,
                            Err(e) => Err(e),
                        }
                    }
                    None => Err(Error::Unsupported("no input leg".into())),
                },
            };
            out.push(outcome(i, r, None));
            if out.last().is_some_and(|o| !o.ok) {
                break; // stop at first failure — later actions may depend on it
            }
        }
        Ok(out)
    }

    fn capabilities(&self) -> ComputerCaps {
        Legs {
            capture: self.capture.is_some(),
            input_pointer: self.input.is_some(),
            input_keyboard: self.input.is_some(),
            ax: self.ax.is_some(),
            overlay: matches!(self.probe.kind, SessionKind::X11),
            global_hotkey: self.hotkey.is_some(),
        }
        .into()
    }
}

use super::Legs;

/// Resolve any `Target`s inside an action ahead of dispatch — keeps the
/// error on the failing action's Outcome rather than mid-leg.
async fn pre_resolve(
    ax: Option<&dyn Ax>,
    displays: &[oxdive_core::computer::DisplayInfo],
    action: &oxdive_core::action::Action,
) -> Result<()> {
    use oxdive_core::action::Action::*;
    let targets: &[&oxdive_core::action::Target] = match action {
        LeftClick(a) | RightClick(a) | DoubleClick(a) | MiddleClick(a) | Move(a)
        | PointerEmphasis(a) => &[&a.target],
        Drag(a) => &[&a.from, &a.to],
        Scroll(a) => match &a.target {
            Some(t) => &[t],
            None => &[],
        },
        _ => &[],
    };
    for t in targets {
        resolve_target(ax, t, displays).await?;
    }
    Ok(())
}

#[cfg(test)]
mod display_tests {
    //! Display-requiring integration tests — `#[ignore]` behind
    //! `OXDIVE_TEST_DISPLAY` per the substrate-testing ADR. CI runs them
    //! under `dbus-run-session xvfb-run`; a bare `cargo test` skips them.

    use super::*;

    fn display_on() -> bool {
        std::env::var_os("OXDIVE_TEST_DISPLAY").is_some()
    }

    /// NOTE: fails on WSLg — XWayland's root has no real framebuffer for
    /// xcb GetImage (`xcb protocol error`). Real xvfb has one; the CI
    /// display job is the gate (substrate-testing ADR).
    #[tokio::test]
    #[ignore = "needs a real X display — OXDIVE_TEST_DISPLAY=1"]
    async fn capture_returns_a_frame() {
        if !display_on() {
            return;
        }
        let c = LinuxComputer::detect();
        assert!(c.capabilities().capture, "no capture leg");
        let obs = c
            .observe(ObserveHint {
                frame: true,
                ax: false,
            })
            .await
            .unwrap();
        let f = obs.frame.expect("frame expected under X11");
        assert!(f.width > 0 && f.height > 0 && !f.data.is_empty());
        assert!(!obs.displays.is_empty());
    }

    #[tokio::test]
    #[ignore = "needs a real X display — OXDIVE_TEST_DISPLAY=1"]
    async fn input_leg_constructs_on_x11() {
        if !display_on() {
            return;
        }
        let c = LinuxComputer::detect();
        assert!(c.capabilities().input_pointer, "no input leg");
        // CursorPosition is a no-op query path — exercises leg plumbing.
        use oxdive_core::action::Action;
        let batch = ActionBatch {
            schema_version: 1,
            actions: vec![Action::CursorPosition, Action::Wait { ms: 1 }],
        };
        let out = c.act(&batch).await.unwrap();
        assert_eq!(out.len(), 2);
        assert!(out.iter().all(|o| o.ok), "outcomes: {out:?}");
    }

    #[tokio::test]
    #[ignore = "needs a11y bus — OXDIVE_TEST_DISPLAY=1 under dbus session"]
    async fn ax_leg_reports_tree_or_clean_error() {
        if !display_on() {
            return;
        }
        let c = LinuxComputer::detect();
        if !c.capabilities().ax {
            return; // no bus — leg absent is valid
        }
        let obs = c
            .observe(ObserveHint {
                frame: false,
                ax: true,
            })
            .await
            .unwrap();
        // Either a tree, or None when the bus exists but the registry
        // is empty — never a panic, never a hang.
        if let Some(t) = obs.ax {
            assert!(!t.root.role.is_empty());
        }
    }
}
