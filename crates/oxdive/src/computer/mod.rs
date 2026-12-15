//! Desktop substrate backends — the [`oxdive_core::computer::Computer`]
//! implementations, cfg-gated per OS (`context/decisions/os-strategy.md`).
//!
//! Pre-shaped for promotion to an `oxdive-computer` crate if a second
//! consumer ever needs the substrate without the app.
//!
//! ## Linux leg map (WI-0002, `linux-backend-org` ADR)
//!
//! One [`LinuxComputer`] composes four independent legs — capture, input,
//! hotkey, ax — each `Option`; `capabilities()` reflects what actually
//! constructed. X11 is full-coverage; Wayland legs are portal/wlroots
//! best-effort (`wayland-legs` ADR).

mod diff;
mod resolve;

#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(target_os = "linux")]
pub use linux::LinuxComputer;

use async_trait::async_trait;
use oxdive_core::action::{Action, AxSelector, Rect, Target};
use oxdive_core::computer::{AxTree, ComputerCaps, Frame, FrameDiff, Outcome};
use oxdive_core::{Error, Result};

/// An event from the global input listener (`takeover-detection` ADR).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputEvent {
    /// A registered chord fired (0 = summon, 1 = Esc×2 stop).
    Chord(u32),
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
    fn displays(&self) -> Result<Vec<oxdive_core::computer::DisplayInfo>>;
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
}

/// Resolve a [`Target`] to a global screen coordinate.
///
/// Ladder (`ax-resolution` ADR): `Ax` → ax leg → `bounds_hint` → error;
/// `Point` → display-bounds validation.
async fn resolve_target(
    ax_leg: Option<&dyn Ax>,
    target: &Target,
    displays: &[oxdive_core::computer::DisplayInfo],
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
fn outcome(index: usize, r: Result<()>, diff: Option<FrameDiff>) -> Outcome {
    match r {
        Ok(()) => Outcome {
            index,
            ok: true,
            error: None,
            diff,
        },
        Err(e) => Outcome {
            index,
            ok: false,
            error: Some(e.to_string()),
            diff,
        },
    }
}

/// Which observe/act legs are present — used by tests and `capabilities()`.
#[derive(Debug, Clone, Copy, Default)]
struct Legs {
    capture: bool,
    input_pointer: bool,
    input_keyboard: bool,
    ax: bool,
    overlay: bool,
    global_hotkey: bool,
}

impl From<Legs> for ComputerCaps {
    fn from(l: Legs) -> Self {
        ComputerCaps {
            capture: l.capture,
            input_pointer: l.input_pointer,
            input_keyboard: l.input_keyboard,
            ax: l.ax,
            overlay: l.overlay,
            global_hotkey: l.global_hotkey,
        }
    }
}

// WI-0011: Windows backend — xcap DXGI/WGC + enigo SendInput + uiautomation.
#[cfg(windows)]
pub mod windows {
    // WI-0011 lands the implementation.
}

// WI-0014: macOS backend — ScreenCaptureKit + CGEvent + xa11y-macos.
#[cfg(target_os = "macos")]
pub mod macos {
    // WI-0014 lands the implementation.
}
