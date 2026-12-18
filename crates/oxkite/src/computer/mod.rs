//! Desktop substrate backends — the [`oxkite_core::computer::Computer`]
//! implementations, cfg-gated per OS (`context/decisions/os-strategy.md`).
//!
//! Pre-shaped for promotion to an `oxkite-computer` crate if a second
//! consumer ever needs the substrate without the app.
//!
//! ## Linux leg map (WI-0002, `linux-backend-org` ADR)
//!
//! One [`LinuxComputer`] composes four independent legs — capture, input,
//! hotkey, ax — each `Option`; `capabilities()` reflects what actually
//! constructed. X11 is full-coverage; Wayland legs are portal/wlroots
//! best-effort (`wayland-legs` ADR).

mod diff;
pub(crate) mod enigo_input;
pub(crate) mod rdev_events;
mod resolve;

#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(target_os = "linux")]
pub use linux::LinuxComputer;

use async_trait::async_trait;
use oxkite_core::action::{Action, AxSelector, Rect, Target};
use oxkite_core::computer::{AxTree, Frame, FrameDiff, FrameFormat, Outcome, OutcomeData};
use oxkite_core::{Error, Result};

/// Normalize a leaf→root role chain into an `AxTree.focus_path`:
/// reversed to root→leaf order and lowercased — the
/// `focus-path-encoding` ADR's selector-compatible convention shared
/// by every leg (AT-SPI, UIA, xa11y).
pub(crate) fn roles_to_path(mut leaf_first: Vec<String>) -> Vec<String> {
    leaf_first.reverse();
    leaf_first.iter().map(|r| r.to_lowercase()).collect()
}

/// Guarantee `leaf_first`'s outer segment is `app_role` — caps a
/// complete parent chain or supplies the whole path when the element
/// tier found nothing (deepest-determinable-prefix granularity). Pure;
/// shared by every leg's focus query. Only real on macOS today — the
/// AT-SPI/UIA legs build their own chains.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn cap_with_app(leaf_first: &mut Vec<String>, app_role: &str) {
    if leaf_first.last() != Some(&app_role.to_lowercase()) {
        leaf_first.push(app_role.to_lowercase());
    }
}

/// An event from the global input listener (`takeover-detection` ADR).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputEvent {
    /// A registered chord fired (0 = summon, 1 = Esc×2 stop).
    Chord(u32),
    /// A hold-flagged chord ended — the trigger or a required
    /// modifier released while held (`hold-to-speak-release` ADR).
    /// Non-hold chords never emit this.
    ChordRelease(u32),
    /// Raw input activity not attributable to agent synthesis —
    /// the takeover-detection signal.
    Activity,
}

/// Synthesized-input classes [`ActuationLog`] correlates against raw
/// events (rdev event types map 1:1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActKind {
    /// Key press or release.
    Key,
    /// Mouse button press or release.
    Button,
    /// Pointer move.
    Move,
    /// Scroll/wheel.
    Scroll,
}

/// Shared record of what the `Input` leg synthesized and when — the
/// `InputEvents` leg drops raw events matching a recent entry, since
/// XTest/enigo output is indistinguishable from real input on the bus.
#[derive(Debug, Clone)]
pub struct ActuationLog {
    inner:
        std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<(std::time::Instant, ActKind)>>>,
}

impl Default for ActuationLog {
    fn default() -> Self {
        Self {
            inner: std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::new())),
        }
    }
}

impl ActuationLog {
    /// Fresh empty log (shared via `clone`).
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a synthesized event — call before emitting it so the
    /// listener can't see an unlogged echo.
    pub fn record(&self, kind: ActKind) {
        self.record_span(kind, std::time::Duration::ZERO);
    }

    /// Record synthesized output whose echoes span `dur` — the entry
    /// stays "recent" until `dur` elapses plus the match window
    /// (a `Type` of N chars echoes for N × the per-key delay).
    pub fn record_span(&self, kind: ActKind, dur: std::time::Duration) {
        const CAP: usize = 512;
        let mut q = self.inner.lock().unwrap();
        if q.len() >= CAP {
            q.pop_front();
        }
        q.push_back((std::time::Instant::now() + dur, kind));
    }

    /// Whether a raw event of `kind` arriving now is agent-synthesized
    /// (a log entry of the same kind within `window`).
    pub fn is_synthesized(&self, kind: ActKind, window: std::time::Duration) -> bool {
        let now = std::time::Instant::now();
        let q = self.inner.lock().unwrap();
        q.iter()
            .rev()
            .take_while(|(t, _)| now.duration_since(*t) <= window)
            .any(|(_, k)| *k == kind)
    }
}

/// Screen-capture leg.
#[async_trait]
trait Capture: Send + Sync {
    /// All connected displays (canonical coords).
    fn displays(&self) -> Result<Vec<oxkite_core::computer::DisplayInfo>>;
    /// One full frame for `display_id`. `Ok(None)` = leg present but the
    /// capture failed transiently (e.g. portal consent pending).
    async fn frame(&self, display_id: u32) -> Result<Option<Frame>>;
}

/// Input-synthesis leg — receives already-resolved coordinates.
#[async_trait]
trait Input: Send + Sync {
    /// Dispatch one actuation action with resolved point coordinates.
    /// Observation/overlay/control actions never reach this trait.
    async fn act(&self, action: &Action) -> Result<()>;
    /// Current pointer position in global coords, when queryable.
    fn pointer_pos(&self) -> Option<(i32, i32)> {
        None
    }
}

/// Global input-events leg — chords AND user-activity detection over
/// one OS listener (`takeover-detection` ADR). Backends without raw
/// input listening (portal/Wayland) emit `Chord` only.
trait InputEvents: Send + Sync {
    /// Start listening; events arrive on the returned receiver.
    /// `Chord` events are sacred; `Activity` may coalesce/drop.
    fn listen(&self) -> Result<tokio::sync::mpsc::Receiver<InputEvent>>;
}

/// Accessibility leg — selector resolution and tree snapshots.
#[async_trait]
trait Ax: Send + Sync {
    /// Resolve a selector to screen-absolute bounds.
    async fn resolve(&self, selector: &AxSelector) -> Result<Rect>;
    /// Snapshot the AX tree.
    async fn tree(&self) -> Result<AxTree>;
    /// Focused-application identity for grant keying
    /// (`focused-app-contract` ADR) — default: undeterminable.
    async fn focused_app(&self) -> Option<String> {
        None
    }
}

/// Resolve a [`Target`] to a global screen coordinate.
///
/// Ladder (`ax-resolution` ADR): `Ax` → ax leg → `bounds_hint` → error;
/// `Point` → display-bounds validation.
async fn resolve_target(
    ax_leg: Option<&dyn Ax>,
    target: &Target,
    displays: &[oxkite_core::computer::DisplayInfo],
) -> Result<(i32, i32)> {
    match target {
        Target::Ax(sel) => {
            if let Some(ax) = ax_leg {
                match ax.resolve(sel).await {
                    Ok(r) => return Ok((r.x + r.w as i32 / 2, r.y + r.h as i32 / 2)),
                    Err(e) => {
                        if let Some(hint) = sel.bounds_hint {
                            tracing::debug!("ax resolve failed ({e}); using bounds_hint");
                            return Ok((hint.x + hint.w as i32 / 2, hint.y + hint.h as i32 / 2));
                        }
                        return Err(e);
                    }
                }
            }
            if let Some(hint) = sel.bounds_hint {
                return Ok((hint.x + hint.w as i32 / 2, hint.y + hint.h as i32 / 2));
            }
            Err(Error::Unsupported(
                "ax target but no accessibility leg and no bounds_hint".into(),
            ))
        }
        Target::Point { display_id, x, y } => {
            let d = displays
                .iter()
                .find(|d| d.id == *display_id)
                .or_else(|| displays.first());
            match d {
                Some(d) if point_in(&d.bounds, *x, *y) => Ok((d.bounds.x + *x, d.bounds.y + *y)),
                Some(d) => Err(Error::Substrate(format!(
                    "point ({x},{y}) outside display {display_id} bounds {:?}",
                    d.bounds
                ))),
                None => Err(Error::Substrate(
                    "point target but no displays reported".into(),
                )),
            }
        }
    }
}

fn point_in(r: &Rect, x: i32, y: i32) -> bool {
    x >= 0 && y >= 0 && x < r.w as i32 && y < r.h as i32
}

/// Compose an `Outcome` for one executed action; attaches a bbox diff
/// when the capture leg produced consecutive frames.
fn outcome(
    index: usize,
    r: Result<()>,
    diff: Option<FrameDiff>,
    data: Option<OutcomeData>,
) -> Outcome {
    match r {
        Ok(()) => Outcome {
            index,
            ok: true,
            error: None,
            diff,
            data,
        },
        Err(e) => Outcome {
            index,
            ok: false,
            error: Some(e.to_string()),
            diff,
            data: None,
        },
    }
}

/// Encode a frame as a `data:image/png;base64` URL for the wire —
/// raw RGBA legs are PNG-encoded here. Shared by the observation
/// serializer and the WI-0019 pulled-screenshot payload.
pub(crate) fn frame_data_url(f: &Frame) -> String {
    use base64::Engine;
    match f.format {
        FrameFormat::Png => {
            format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(&f.data)
            )
        }
        FrameFormat::Rgba => {
            // Encode raw RGBA → PNG for the wire.
            let png = image::RgbaImage::from_raw(f.width, f.height, f.data.to_vec())
                .and_then(|img| {
                    let mut buf = std::io::Cursor::new(Vec::new());
                    image::DynamicImage::ImageRgba8(img)
                        .write_to(&mut buf, image::ImageFormat::Png)
                        .ok()?;
                    Some(buf.into_inner())
                })
                .unwrap_or_default();
            format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(png)
            )
        }
    }
}

/// Contain xcap panics — its Wayland backend (libwayshot-xcap)
/// *panics*, not Errs, on compositors lacking `zxdg_output_manager_v1`
/// v3 (e.g. WSLg). The substrate contract is degrade-don't-panic, so
/// every xcap call funnels through here. The default panic hook still
/// prints to stderr — the tracing line exists so `RUST_LOG` shows the
/// payload too.
fn xcap_guard<T>(f: impl FnOnce() -> T) -> Option<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(v) => Some(v),
        Err(p) => {
            let msg = p
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| p.downcast_ref::<&str>().copied())
                .unwrap_or("unknown panic");
            tracing::warn!("xcap call panicked (contained): {msg}");
            None
        }
    }
}

/// All connected displays via xcap (cross-platform) as canonical
/// `(index, Monitor)` pairs — the legs' raw enumeration.
pub(crate) fn xcap_displays() -> Result<Vec<(u32, xcap::Monitor)>> {
    let monitors = xcap_guard(xcap::Monitor::all)
        .ok_or_else(|| Error::Substrate("xcap monitor enumeration panicked".into()))?
        .map_err(|e| Error::Substrate(format!("xcap monitors: {e}")))?;
    Ok(monitors
        .into_iter()
        .enumerate()
        .map(|(i, m)| (i as u32, m))
        .collect())
}

/// `Monitor` → `DisplayInfo` — the accessor calls (`scale_factor` on
/// Wayland) hit the same libwayshot path, so they get the same
/// containment: a panicking monitor is skipped, not fatal.
pub(crate) fn monitor_display_info(
    id: u32,
    m: &xcap::Monitor,
) -> Option<oxkite_core::computer::DisplayInfo> {
    xcap_guard(|| {
        Some(oxkite_core::computer::DisplayInfo {
            id,
            bounds: Rect {
                x: m.x().ok()?,
                y: m.y().ok()?,
                w: m.width().ok()?,
                h: m.height().ok()?,
            },
            scale: m.scale_factor().unwrap_or(1.0),
            primary: m.is_primary().unwrap_or(false),
        })
    })
    .flatten()
}

/// `capture_image` — the Wayland screenshot path opens the same
/// wayshot connection, so it gets the same containment.
pub(crate) fn xcap_capture(monitor: &xcap::Monitor) -> Result<xcap::image::RgbaImage> {
    xcap_guard(|| monitor.capture_image())
        .ok_or_else(|| Error::Substrate("xcap capture panicked".into()))?
        .map_err(|e| Error::Substrate(format!("xcap capture: {e}")))
}

/// Displays as `DisplayInfo` for UI/session consumption — same
/// enumeration the substrate's `Capture` legs report. When xcap
/// yields nothing on Linux (WSLg: xcb enumeration works but every
/// accessor hits the wayshot path and panics), fall back to the X11
/// root geometry so window placement still works — capture itself
/// stays honestly degraded.
pub fn displays() -> Result<Vec<oxkite_core::computer::DisplayInfo>> {
    let infos = xcap_display_infos()?;
    #[cfg(target_os = "linux")]
    if infos.is_empty()
        && let Some(d) = x11_root_display()
    {
        tracing::info!("xcap reported no usable displays; using X11 root geometry");
        return Ok(vec![d]);
    }
    Ok(infos)
}

/// xcap enumeration → `DisplayInfo`s. On Linux an enumeration failure
/// (including a panicking `Monitor::all`) degrades to an empty list so
/// the X11-root fallback applies; elsewhere the error propagates.
#[cfg(target_os = "linux")]
fn xcap_display_infos() -> Result<Vec<oxkite_core::computer::DisplayInfo>> {
    match xcap_displays() {
        Ok(ms) => Ok(ms
            .iter()
            .filter_map(|(i, m)| monitor_display_info(*i, m))
            .collect()),
        Err(e) => {
            tracing::warn!("xcap display enumeration failed: {e}");
            Ok(Vec::new())
        }
    }
}

/// xcap enumeration → `DisplayInfo`s.
#[cfg(not(target_os = "linux"))]
fn xcap_display_infos() -> Result<Vec<oxkite_core::computer::DisplayInfo>> {
    Ok(xcap_displays()?
        .iter()
        .filter_map(|(i, m)| monitor_display_info(*i, m))
        .collect())
}

/// Last-resort display rect from the X11 root window — used only when
/// xcap reports zero usable monitors. Scale is 1.0: X11 root geometry
/// is already physical px.
#[cfg(target_os = "linux")]
fn x11_root_display() -> Option<oxkite_core::computer::DisplayInfo> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::ConnectionExt;
    let (conn, screen) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots.get(screen)?.root;
    let geom = conn.get_geometry(root).ok()?.reply().ok()?;
    Some(oxkite_core::computer::DisplayInfo {
        id: 0,
        bounds: Rect {
            x: 0,
            y: 0,
            w: geom.width as u32,
            h: geom.height as u32,
        },
        scale: 1.0,
        primary: true,
    })
}

/// Resolve every `Target`/`Point` inside `action` and return a rewritten
/// clone carrying only global-coordinate `Target::Point`s. Legs receive
/// already-resolved coords (the `Input` trait contract) — contract
/// `Point` coords are display-relative, `Target::Ax` resolves via the
/// ax leg / `bounds_hint` ladder. Resolution errors land on the action's
/// Outcome rather than mid-leg.
async fn resolve_action(
    ax: Option<&dyn Ax>,
    displays: &[oxkite_core::computer::DisplayInfo],
    action: &oxkite_core::action::Action,
) -> Result<oxkite_core::action::Action> {
    use oxkite_core::action::{Action::*, Point, Target};
    /// One target → global-coord `Target::Point` (`display_id` is
    /// meaningless once coords are global — legs ignore it).
    async fn gtarget(
        ax: Option<&dyn Ax>,
        displays: &[oxkite_core::computer::DisplayInfo],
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
    use oxkite_core::action::{Action, AxSelector, PointerArgs, Rect, Target};
    use oxkite_core::computer::{AxNode, AxTree, DisplayInfo};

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
        use oxkite_core::action::{DragArgs, Point};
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

/// Which observe/act legs are present — used by tests and `capabilities()`.
#[derive(Debug, Clone, Copy, Default)]
#[cfg(any(target_os = "linux", windows))]
struct Legs {
    capture: bool,
    input_pointer: bool,
    input_keyboard: bool,
    ax: bool,
    overlay: bool,
    global_hotkey: bool,
}

#[cfg(any(target_os = "linux", windows))]
impl From<Legs> for oxkite_core::computer::ComputerCaps {
    fn from(l: Legs) -> Self {
        oxkite_core::computer::ComputerCaps {
            capture: l.capture,
            input_pointer: l.input_pointer,
            input_keyboard: l.input_keyboard,
            ax: l.ax,
            overlay: l.overlay,
            global_hotkey: l.global_hotkey,
        }
    }
}

// WI-0011: Windows backend — xcap DXGI/GDI + enigo SendInput + UIA.
#[cfg(windows)]
pub mod windows;

#[cfg(windows)]
pub use windows::WindowsComputer;

// WI-0014: macOS backend — ScreenCaptureKit + CGEvent + xa11y-macos.
#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(any(target_os = "macos", test))]
mod xa11y_select;

#[cfg(target_os = "macos")]
pub use macos::MacComputer;

/// macOS TCC grant state — `macos-permissions` ADR. Probed at
/// `MacComputer` construction; each leg lowers its capability flag
/// when its grant is absent rather than erroring.
#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GrantStatus {
    /// Screen Recording (ScreenCaptureKit capture).
    pub screen_recording: bool,
    /// Accessibility (CGEvent input + AX tree — same grant).
    pub accessibility: bool,
    /// Input Monitoring (CGEventTap → hotkeys + takeover activity).
    pub input_monitoring: bool,
}
