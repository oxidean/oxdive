//! Linux substrate — one [`LinuxComputer`], four optional legs
//! (`linux-backend-org` ADR).

mod atspi;
pub mod detect;
mod portal;
mod wayland_wlr;
mod x11;

use detect::{SessionKind, SessionProbe};

use async_trait::async_trait;
use oxkite_core::action::ActionBatch;
use oxkite_core::computer::{
    Computer, ComputerCaps, Frame, Observation, ObserveHint, Outcome, OutcomeData,
};
use oxkite_core::{Error, Result};
use tokio::sync::Mutex;

use super::{ActuationLog, Ax, Capture, Input, InputEvent, InputEvents, outcome, resolve_action};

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
            SessionKind::X11 => x11::x11_input(actuation.clone())
                .map(|i| Box::new(i) as Box<dyn Input>)
                .map_err(|e| tracing::warn!("x11 input leg unavailable: {e}"))
                .ok(),
            SessionKind::Wayland => wayland_wlr::pick_input(&probe, actuation.clone()),
        };
        let events: Option<Box<dyn InputEvents>> = match &probe.kind {
            SessionKind::X11 => super::rdev_events::RdevInputEvents::new(actuation)
                .map(|h| Box::new(h) as Box<dyn InputEvents>)
                .map_err(|e| tracing::warn!("x11 input-events leg unavailable: {e}"))
                .ok(),
            SessionKind::Wayland => {
                // `wayland-leg-ladder` ADR: portal legs need a session
                // bus — without one the leg is absent and the
                // `global_hotkey` cap honestly reports false.
                if !probe.has_session_bus {
                    tracing::warn!("no session bus — portal input-events leg absent");
                    None
                } else {
                    portal::PortalInputEvents::new()
                        .map(|h| Box::new(h) as Box<dyn InputEvents>)
                        .map_err(|e| tracing::warn!("portal input-events leg unavailable: {e}"))
                        .ok()
                }
            }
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

#[async_trait]
impl Computer for LinuxComputer {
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
        // nothing else to return (spec AC3).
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
                        None => (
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
                            // dispatch — legs receive already-resolved coords
                            // and resolution errors land on this outcome.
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
            // last-seen frame; a capture failure degrades to diff None,
            // never fails the outcome.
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

    /// Focused-app identity routes to the AT-SPI leg — the only leg
    /// that can answer (`focused-app-contract` ADR).
    async fn focused_app(&self) -> Option<String> {
        self.ax.as_deref()?.focused_app().await
    }
}

use super::Legs;

#[cfg(test)]
mod display_tests {
    //! Display-requiring integration tests — `#[ignore]` behind
    //! `OXKITE_TEST_DISPLAY` per the substrate-testing ADR. CI runs them
    //! under `dbus-run-session xvfb-run`; a bare `cargo test` skips them.

    use super::*;

    fn display_on() -> bool {
        std::env::var_os("OXKITE_TEST_DISPLAY").is_some()
    }

    /// NOTE: fails on WSLg — XWayland's root has no real framebuffer for
    /// xcb GetImage (`xcb protocol error`). Real xvfb has one; the CI
    /// display job is the gate (substrate-testing ADR).
    #[tokio::test]
    #[ignore = "needs a real X display — OXKITE_TEST_DISPLAY=1"]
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
    #[ignore = "needs a real X display — OXKITE_TEST_DISPLAY=1"]
    async fn input_leg_constructs_on_x11() {
        if !display_on() {
            return;
        }
        let c = LinuxComputer::detect();
        assert!(c.capabilities().input_pointer, "no input leg");
        // CursorPosition is a no-op query path — exercises leg plumbing.
        use oxkite_core::action::Action;
        let batch = ActionBatch {
            schema_version: 1,
            actions: vec![Action::CursorPosition, Action::Wait { ms: 1 }],
        };
        let out = c.act(&batch).await.unwrap();
        assert_eq!(out.len(), 2);
        assert!(out.iter().all(|o| o.ok), "outcomes: {out:?}");
    }

    #[tokio::test]
    #[ignore = "needs a11y bus — OXKITE_TEST_DISPLAY=1 under dbus session"]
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

    #[tokio::test]
    #[ignore = "needs a11y bus — OXKITE_TEST_DISPLAY=1 under dbus session"]
    async fn ax_leg_focus_path_shape() {
        // WI-0021: when a tree exists, `focus_path` is a valid Option —
        // Some ⇒ nonempty, all-lowercase segments (the selector-
        // compatible encoding); None ⇒ nothing determinable, which is
        // also a legal answer (headless registry, no focused app).
        // What must never happen: an error out of tree(), a panic, a hang.
        if !display_on() {
            return;
        }
        let c = LinuxComputer::detect();
        if !c.capabilities().ax {
            return;
        }
        let obs = c
            .observe(ObserveHint {
                frame: false,
                ax: true,
            })
            .await
            .unwrap();
        let Some(t) = obs.ax else { return };
        if let Some(path) = &t.focus_path {
            assert!(
                !path.is_empty(),
                "focus_path Some must be a nonempty prefix"
            );
            assert!(
                path.iter()
                    .all(|s| s.chars().all(|c| c.is_lowercase() || !c.is_alphabetic())),
                "focus_path entries must be lowercase roles: {path:?}"
            );
        }
    }
}

#[cfg(test)]
mod leg_gate_tests {
    //! WI-0025 — portal legs gate on the session bus so cap flags stay
    //! honest (wayland-leg-ladder ADR).
    use super::*;
    use detect::Compositor;

    fn wayland_probe(bus: bool) -> SessionProbe {
        SessionProbe {
            kind: SessionKind::Wayland,
            compositor: Compositor::Gnome,
            has_session_bus: bus,
        }
    }

    #[test]
    fn events_leg_absent_without_bus() {
        let c = LinuxComputer::from_probe(wayland_probe(false));
        assert!(!c.capabilities().global_hotkey);
        assert!(c.events.is_none());
    }

    #[test]
    fn events_leg_present_with_bus() {
        let c = LinuxComputer::from_probe(wayland_probe(true));
        // Portal legs are "mechanism exists" — consent unknown until
        // first use; presence with a bus is the honest cap.
        assert!(c.capabilities().global_hotkey);
        assert!(c.events.is_some());
    }
}

#[cfg(test)]
mod degrade_tests {
    //! WI-0018 AC1–AC3 — failed channels degrade to `warnings`
    //! instead of erroring; Err only when every requested channel
    //! failed.
    use super::*;
    use detect::Compositor;
    use oxkite_core::computer::{AxNode, AxTree, DisplayInfo};

    struct FailCapture;
    #[async_trait]
    impl Capture for FailCapture {
        fn displays(&self) -> Result<Vec<DisplayInfo>> {
            Ok(vec![DisplayInfo {
                id: 0,
                bounds: oxkite_core::action::Rect {
                    x: 0,
                    y: 0,
                    w: 1920,
                    h: 1080,
                },
                scale: 1.0,
                primary: true,
            }])
        }
        async fn frame(&self, _: u32) -> Result<Option<Frame>> {
            Err(Error::Substrate("xcb protocol error".into()))
        }
    }

    struct FailAx;
    #[async_trait]
    impl Ax for FailAx {
        async fn resolve(
            &self,
            _: &oxkite_core::action::AxSelector,
        ) -> Result<oxkite_core::action::Rect> {
            Err(Error::Substrate("ax resolve".into()))
        }
        async fn tree(&self) -> Result<AxTree> {
            Err(Error::Substrate("dbus timeout".into()))
        }
    }

    struct OkAx;
    #[async_trait]
    impl Ax for OkAx {
        async fn resolve(
            &self,
            _: &oxkite_core::action::AxSelector,
        ) -> Result<oxkite_core::action::Rect> {
            Err(Error::Substrate("unneeded".into()))
        }
        async fn tree(&self) -> Result<AxTree> {
            Ok(AxTree {
                root: AxNode {
                    role: "desktop".into(),
                    name: None,
                    bounds: None,
                    value: None,
                    children: vec![],
                },
                focus_path: None,
            })
        }
    }

    fn computer(capture: Option<Box<dyn Capture>>, ax: Option<Box<dyn Ax>>) -> LinuxComputer {
        LinuxComputer {
            capture,
            input: None,
            events: None,
            ax,
            last_frames: Mutex::new(Vec::new()),
            probe: SessionProbe {
                kind: SessionKind::X11,
                compositor: Compositor::NotWayland,
                has_session_bus: false,
            },
        }
    }

    /// AC1 — frame Err degrades: ax still returns, warning carries text.
    #[tokio::test]
    async fn frame_err_degrades_to_warning() {
        let c = computer(Some(Box::new(FailCapture)), Some(Box::new(OkAx)));
        let obs = c
            .observe(ObserveHint {
                frame: true,
                ax: true,
            })
            .await
            .expect("ax survives capture failure");
        assert!(obs.frame.is_none());
        assert!(obs.ax.is_some());
        assert!(
            obs.warnings.iter().any(|w| w.contains("capture failed")),
            "warnings: {:?}",
            obs.warnings
        );
    }

    /// AC2 — ax Err degrades: warning carries "ax tree failed".
    #[tokio::test]
    async fn ax_err_degrades_to_warning() {
        let c = computer(None, Some(Box::new(FailAx)));
        let obs = c
            .observe(ObserveHint {
                frame: false,
                ax: true,
            })
            .await
            .unwrap();
        assert!(obs.ax.is_none());
        assert!(
            obs.warnings.iter().any(|w| w.contains("ax tree failed")),
            "warnings: {:?}",
            obs.warnings
        );
    }

    /// AC3 — sole-channel rule: frame-only observe with frame Err → Err.
    #[tokio::test]
    async fn sole_channel_failure_errors() {
        let c = computer(Some(Box::new(FailCapture)), Some(Box::new(OkAx)));
        let err = c
            .observe(ObserveHint {
                frame: true,
                ax: false,
            })
            .await
            .expect_err("sole requested channel failed");
        assert!(err.to_string().contains("capture failed"), "{err}");
    }
}

#[cfg(test)]
mod perception_tests {
    //! WI-0019 AC1/AC2/AC5 — perception actions return real data or an
    //! honest ok:false.
    use super::*;
    use detect::Compositor;
    use oxkite_core::action::{ActionBatch, SCHEMA_VERSION};
    use oxkite_core::computer::DisplayInfo;

    struct PosInput; // pointer at (42, 24)
    #[async_trait]
    impl Input for PosInput {
        async fn act(&self, _: &oxkite_core::action::Action) -> Result<()> {
            Ok(())
        }
        fn pointer_pos(&self) -> Option<(i32, i32)> {
            Some((42, 24))
        }
    }

    struct NoPosInput; // leg present, position unreadable
    #[async_trait]
    impl Input for NoPosInput {
        async fn act(&self, _: &oxkite_core::action::Action) -> Result<()> {
            Ok(())
        }
        fn pointer_pos(&self) -> Option<(i32, i32)> {
            None
        }
    }

    struct ShotCapture; // emits one RGBA frame
    #[async_trait]
    impl Capture for ShotCapture {
        fn displays(&self) -> Result<Vec<DisplayInfo>> {
            Ok(vec![DisplayInfo {
                id: 0,
                bounds: oxkite_core::action::Rect {
                    x: 0,
                    y: 0,
                    w: 2,
                    h: 2,
                },
                scale: 1.0,
                primary: true,
            }])
        }
        async fn frame(&self, _: u32) -> Result<Option<Frame>> {
            Ok(Some(Frame {
                display_id: 0,
                width: 2,
                height: 2,
                format: oxkite_core::computer::FrameFormat::Rgba,
                data: bytes::Bytes::from_static(&[0u8; 16]),
            }))
        }
    }

    fn computer(capture: Option<Box<dyn Capture>>, input: Option<Box<dyn Input>>) -> LinuxComputer {
        LinuxComputer {
            capture,
            input,
            events: None,
            ax: None,
            last_frames: Mutex::new(Vec::new()),
            probe: SessionProbe {
                kind: SessionKind::X11,
                compositor: Compositor::NotWayland,
                has_session_bus: false,
            },
        }
    }

    fn batch(actions: Vec<oxkite_core::action::Action>) -> ActionBatch {
        ActionBatch {
            schema_version: SCHEMA_VERSION,
            actions,
        }
    }

    /// AC1 — cursor_position returns the real pointer coords.
    #[tokio::test]
    async fn cursor_position_returns_point() {
        let c = computer(None, Some(Box::new(PosInput)));
        let out = c
            .act(&batch(vec![oxkite_core::action::Action::CursorPosition]))
            .await
            .unwrap();
        assert!(out[0].ok);
        assert!(
            matches!(out[0].data, Some(OutcomeData::Point { x: 42, y: 24 })),
            "data: {:?}",
            out[0].data
        );
    }

    /// AC1 — pointer_pos() None → honest ok:false.
    #[tokio::test]
    async fn cursor_position_unavailable_errors() {
        let c = computer(None, Some(Box::new(NoPosInput)));
        let out = c
            .act(&batch(vec![oxkite_core::action::Action::CursorPosition]))
            .await
            .unwrap();
        assert!(!out[0].ok);
        assert!(out[0].data.is_none());
        assert!(
            out[0]
                .error
                .as_deref()
                .unwrap_or("")
                .contains("unavailable"),
            "{:?}",
            out[0].error
        );
    }

    /// AC2 — screenshot returns an Image datum (data-url + dims).
    #[tokio::test]
    async fn screenshot_returns_image() {
        let c = computer(Some(Box::new(ShotCapture)), None);
        let out = c
            .act(&batch(vec![oxkite_core::action::Action::Screenshot]))
            .await
            .unwrap();
        assert!(out[0].ok, "{:?}", out[0].error);
        match &out[0].data {
            Some(OutcomeData::Image {
                data_url,
                width,
                height,
            }) => {
                assert!(data_url.starts_with("data:image/png;base64,"), "{data_url}");
                assert_eq!((*width, *height), (2, 2));
            }
            other => panic!("expected Image datum: {other:?}"),
        }
    }

    /// AC2 — no capture leg → honest ok:false.
    #[tokio::test]
    async fn screenshot_no_capture_errors() {
        let c = computer(None, Some(Box::new(PosInput)));
        let out = c
            .act(&batch(vec![oxkite_core::action::Action::Screenshot]))
            .await
            .unwrap();
        assert!(!out[0].ok);
        assert!(
            out[0]
                .error
                .as_deref()
                .unwrap_or("")
                .contains("capture unavailable"),
            "{:?}",
            out[0].error
        );
    }

    /// AC5 — wait stays ok:true and reports elapsed text.
    #[tokio::test]
    async fn wait_reports_elapsed() {
        let c = computer(None, Some(Box::new(PosInput)));
        let out = c
            .act(&batch(vec![oxkite_core::action::Action::Wait { ms: 1 }]))
            .await
            .unwrap();
        assert!(out[0].ok);
        assert!(
            matches!(&out[0].data, Some(OutcomeData::Text(t)) if t.contains("waited")),
            "{:?}",
            out[0].data
        );
    }
}
