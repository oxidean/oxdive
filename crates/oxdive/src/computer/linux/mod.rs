//! Linux substrate — one [`LinuxComputer`], four optional legs
//! (`linux-backend-org` ADR).

mod atspi;
pub mod detect;
mod portal;
mod wayland_wlr;
mod x11;

use detect::{SessionKind, SessionProbe};

/// Displays as the overlay/UI needs them (`DisplayInfo` per monitor) —
/// same enumeration as `XcapCapture::displays`.
pub fn displays() -> Result<Vec<oxdive_core::computer::DisplayInfo>> {
    Ok(x11::displays()?
        .into_iter()
        .filter_map(|(i, m)| {
            Some(oxdive_core::computer::DisplayInfo {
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
        .collect())
}

use async_trait::async_trait;
use oxdive_core::action::ActionBatch;
use oxdive_core::computer::{Computer, ComputerCaps, Frame, Observation, ObserveHint, Outcome};
use oxdive_core::{Error, Result};
use tokio::sync::Mutex;

use super::{ActuationLog, Ax, Capture, Input, InputEvent, InputEvents, outcome, resolve_target};

/// The Linux `Computer` — legs are `Option`; missing legs degrade
/// capability flags rather than erroring at construction.
pub struct LinuxComputer {
    capture: Option<Box<dyn Capture>>,
    input: Option<Box<dyn Input>>,
    events: Option<Box<dyn InputEvents>>,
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
        let actuation = ActuationLog::new();
        let input: Option<Box<dyn Input>> = match &probe.kind {
            SessionKind::X11 => x11::X11Input::new(actuation.clone())
                .map(|i| Box::new(i) as Box<dyn Input>)
                .map_err(|e| tracing::warn!("x11 input leg unavailable: {e}"))
                .ok(),
            SessionKind::Wayland => wayland_wlr::pick_input(&probe, actuation.clone()),
        };
        let events: Option<Box<dyn InputEvents>> = match &probe.kind {
            SessionKind::X11 => x11::RdevInputEvents::new(actuation)
                .map(|h| Box::new(h) as Box<dyn InputEvents>)
                .map_err(|e| tracing::warn!("x11 input-events leg unavailable: {e}"))
                .ok(),
            SessionKind::Wayland => portal::PortalInputEvents::new()
                .map(|h| Box::new(h) as Box<dyn InputEvents>)
                .map_err(|e| tracing::warn!("portal input-events leg unavailable: {e}"))
                .ok(),
        };
        // AT-SPI is session-agnostic (D-Bus) — lazy connect; presence of
        // the leg means "we will try", caps.ax reports bus reachability
        // at observe-time instead.
        let ax: Option<Box<dyn Ax>> = Some(Box::new(atspi::AtspiAx::new()));
        Self {
            capture,
            input,
            events,
            ax,
            last_frames: Mutex::new(Vec::new()),
            probe,
        }
    }

    /// Stream of global input events (chords + takeover activity),
    /// when the leg exists. Wayland yields `Chord`-only.
    pub fn input_events(&self) -> Option<Result<tokio::sync::mpsc::Receiver<InputEvent>>> {
        self.events.as_ref().map(|h| h.listen())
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
                        // Resolve targets to global-coord Points before
                        // dispatch — legs receive already-resolved coords
                        // and resolution errors land on this outcome.
                        match resolve_action(self.ax.as_deref(), &displays, action).await {
                            Ok(resolved) => input.act(&resolved).await,
                            Err(e) => Err(e),
                        }
                    }
                    None => Err(Error::Unsupported("no input leg".into())),
                },
            };
            // FrameDiff per action (frame-diff ADR): capture+delta vs
            // last-seen frame; a capture failure degrades to diff None,
            // never fails the outcome.
            let diff = match &self.capture {
                Some(c) => match c.frame(displays.first().map(|d| d.id).unwrap_or(0)).await {
                    Ok(Some(f)) => self.diff_frame(f).await.1,
                    _ => None,
                },
                None => None,
            };
            out.push(outcome(i, r, diff));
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
            global_hotkey: self.events.is_some(),
        }
        .into()
    }
}

use super::Legs;

/// Resolve every `Target`/`Point` inside `action` and return a rewritten
/// clone carrying only global-coordinate `Target::Point`s. Legs receive
/// already-resolved coords (the `Input` trait contract) — contract
/// `Point` coords are display-relative, `Target::Ax` resolves via the
/// ax leg / `bounds_hint` ladder. Resolution errors land on the action's
/// Outcome rather than mid-leg.
async fn resolve_action(
    ax: Option<&dyn Ax>,
    displays: &[oxdive_core::computer::DisplayInfo],
    action: &oxdive_core::action::Action,
) -> Result<oxdive_core::action::Action> {
    use oxdive_core::action::{Action::*, Point, Target};
    /// One target → global-coord `Target::Point` (`display_id` is
    /// meaningless once coords are global — legs ignore it).
    async fn gtarget(
        ax: Option<&dyn Ax>,
        displays: &[oxdive_core::computer::DisplayInfo],
        t: &Target,
    ) -> Result<Target> {
        let (x, y) = resolve_target(ax, t, displays).await?;
        Ok(Target::Point {
            display_id: 0,
            x,
            y,
        })
    }
    let mut a = action.clone();
    match &mut a {
        LeftClick(p) | RightClick(p) | DoubleClick(p) | MiddleClick(p) | Move(p)
        | PointerEmphasis(p) => {
            p.target = gtarget(ax, displays, &p.target).await?;
        }
        Drag(d) => {
            d.from = gtarget(ax, displays, &d.from).await?;
            d.to = gtarget(ax, displays, &d.to).await?;
            if let Some(path) = &mut d.path {
                for pt in path.iter_mut() {
                    let (x, y) = resolve_target(
                        ax,
                        &Target::Point {
                            display_id: pt.display_id,
                            x: pt.x,
                            y: pt.y,
                        },
                        displays,
                    )
                    .await?;
                    *pt = Point {
                        display_id: 0,
                        x,
                        y,
                    };
                }
            }
        }
        Scroll(s) => {
            if let Some(t) = &mut s.target {
                *t = gtarget(ax, displays, t).await?;
            }
        }
        _ => {}
    }
    Ok(a)
}

#[cfg(test)]
mod resolve_tests {
    //! Hermetic `resolve_action` coverage — stub ax leg + synthetic
    //! displays, no real display needed.

    use super::*;
    use oxdive_core::action::{Action, AxSelector, PointerArgs, Rect, Target};
    use oxdive_core::computer::{AxNode, AxTree, DisplayInfo};

    struct StubAx;

    #[async_trait]
    impl Ax for StubAx {
        async fn resolve(&self, _sel: &AxSelector) -> Result<Rect> {
            Ok(Rect {
                x: 500,
                y: 300,
                w: 40,
                h: 20,
            })
        }
        async fn tree(&self) -> Result<AxTree> {
            Ok(AxTree {
                root: AxNode {
                    role: "root".into(),
                    name: None,
                    bounds: None,
                    value: None,
                    children: vec![],
                },
                focus_path: None,
            })
        }
    }

    fn displays() -> Vec<DisplayInfo> {
        vec![DisplayInfo {
            id: 0,
            bounds: Rect {
                x: 100,
                y: 50,
                w: 1920,
                h: 1080,
            },
            scale: 1.0,
            primary: true,
        }]
    }

    fn sel() -> AxSelector {
        AxSelector {
            role: "button".into(),
            name: None,
            path: None,
            bounds_hint: None,
        }
    }

    fn point_of(a: &Action) -> (i32, i32) {
        match a {
            Action::LeftClick(p) => match &p.target {
                Target::Point { x, y, .. } => (*x, *y),
                t => panic!("expected Point, got {t:?}"),
            },
            a => panic!("expected LeftClick, got {a:?}"),
        }
    }

    #[tokio::test]
    async fn ax_target_rewrites_to_resolved_point() {
        // Stub ax resolves (500,300)+center -> global (520,310).
        let a = Action::LeftClick(PointerArgs {
            target: Target::Ax(sel()),
            consequential: false,
        });
        let r = resolve_action(Some(&StubAx), &displays(), &a)
            .await
            .unwrap();
        assert_eq!(point_of(&r), (520, 310));
    }

    #[tokio::test]
    async fn point_target_gains_display_origin() {
        // Display at (100,50): contract (10,20) -> global (110,70).
        let a = Action::LeftClick(PointerArgs {
            target: Target::Point {
                display_id: 0,
                x: 10,
                y: 20,
            },
            consequential: false,
        });
        let r = resolve_action(None, &displays(), &a).await.unwrap();
        assert_eq!(point_of(&r), (110, 70));
    }

    #[tokio::test]
    async fn ax_no_leg_no_hint_errors() {
        let a = Action::LeftClick(PointerArgs {
            target: Target::Ax(sel()),
            consequential: false,
        });
        assert!(resolve_action(None, &displays(), &a).await.is_err());
    }

    #[tokio::test]
    async fn ax_falls_back_to_bounds_hint() {
        let mut s = sel();
        s.bounds_hint = Some(Rect {
            x: 40,
            y: 60,
            w: 20,
            h: 10,
        });
        let a = Action::LeftClick(PointerArgs {
            target: Target::Ax(s),
            consequential: false,
        });
        // No ax leg — hint (40,60)+center -> (50,65).
        let r = resolve_action(None, &displays(), &a).await.unwrap();
        assert_eq!(point_of(&r), (50, 65));
    }

    #[tokio::test]
    async fn drag_path_waypoints_resolve() {
        use oxdive_core::action::{DragArgs, Point};
        let a = Action::Drag(DragArgs {
            from: Target::Ax(sel()),
            to: Target::Point {
                display_id: 0,
                x: 5,
                y: 5,
            },
            path: Some(vec![Point {
                display_id: 0,
                x: 1,
                y: 2,
            }]),
            consequential: false,
        });
        let r = resolve_action(Some(&StubAx), &displays(), &a)
            .await
            .unwrap();
        match r {
            Action::Drag(d) => {
                assert_eq!(
                    d.from,
                    Target::Point {
                        display_id: 0,
                        x: 520,
                        y: 310
                    }
                );
                assert_eq!(
                    d.to,
                    Target::Point {
                        display_id: 0,
                        x: 105,
                        y: 55
                    }
                );
                assert_eq!(
                    d.path,
                    Some(vec![Point {
                        display_id: 0,
                        x: 101,
                        y: 52
                    }])
                );
            }
            r => panic!("expected Drag, got {r:?}"),
        }
    }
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
