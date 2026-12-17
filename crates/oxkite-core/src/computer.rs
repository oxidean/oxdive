//! The desktop-substrate contract — one trait, three cfg-gated backends
//! (see `context/decisions/os-strategy.md`). Implementations do real
//! capture/input/AX per OS; `fake::FakeComputer` (feature `test-support`)
//! is the test seam.

use async_trait::async_trait;
use bytes::Bytes;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::action::{ActionBatch, Rect};

/// What an [`Observation`] request asks for — AX-only is the cheap path.
#[derive(Debug, Clone, Copy, Default)]
pub struct ObserveHint {
    /// Include a screenshot frame.
    pub frame: bool,
    /// Include the accessibility tree.
    pub ax: bool,
}

/// A captured frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// Display this frame came from.
    pub display_id: u32,
    /// Width in physical px.
    pub width: u32,
    /// Height in physical px.
    pub height: u32,
    /// Pixel encoding of `data`.
    pub format: FrameFormat,
    /// Encoded payload (PNG bytes or raw RGBA).
    pub data: Bytes,
}

/// Frame pixel encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameFormat {
    /// PNG-encoded image.
    Png,
    /// Raw RGBA8 pixels.
    Rgba,
}

/// A partial frame update — regions + payload (HCU token-saver pattern).
#[derive(Debug, Clone, PartialEq)]
pub struct FrameDiff {
    /// Display this diff applies to.
    pub display_id: u32,
    /// Changed regions in canonical coordinates.
    pub regions: Vec<Rect>,
    /// Encoded diff payload (same formats as [`Frame`]).
    pub data: Bytes,
}

/// A node in the accessibility snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AxNode {
    /// AX role ("button", "window", ...).
    pub role: String,
    /// Accessible name, when present.
    pub name: Option<String>,
    /// Screen bounds in canonical coordinates, when known.
    pub bounds: Option<Rect>,
    /// Current value (text fields, sliders), when exposed. AT-SPI leg
    /// encodes Value iface `text()` verbatim when present, else
    /// `"cur [min-max]"` with trimmed floats, else bare `"cur"`
    /// (`atspivalue-encoding` ADR).
    pub value: Option<String>,
    /// Child nodes.
    #[serde(default)]
    pub children: Vec<AxNode>,
}

/// A snapshot of the accessibility tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AxTree {
    /// Root node (typically the desktop or focused application).
    pub root: AxNode,
    /// Selector path to the focused node, when determinable.
    ///
    /// Entries are lowercased role names, root→focused — the same form
    /// `AxSelector.path` consumes (ancestor-role subsequence), so a
    /// populated path is valid selector input (`focus-path-encoding`
    /// ADR). Legs report the deepest determinable prefix: element path
    /// ideal, app-only segment when the element tier is
    /// undeterminable; `None` only when nothing is determinable
    /// (no focused app, headless, query failure).
    pub focus_path: Option<Vec<String>>,
}

/// A connected display in canonical coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DisplayInfo {
    /// Display index — the `display_id` actions reference.
    pub id: u32,
    /// Bounds in global physical-px space.
    pub bounds: Rect,
    /// HiDPI scale factor.
    pub scale: f32,
    /// Whether this is the primary display.
    pub primary: bool,
}

/// The result of observing the desktop. Optional channels reflect
/// capability — a Wayland backend may return `ax: None`.
/// `warnings` carries per-channel degrade text (WI-0018): a failed
/// channel reports here instead of erroring, so the surviving
/// channels still return and the user/model learn what's missing.
#[derive(Debug)]
pub struct Observation {
    /// Screenshot, when requested and supported.
    pub frame: Option<Frame>,
    /// Accessibility snapshot, when requested and supported.
    pub ax: Option<AxTree>,
    /// All connected displays.
    pub displays: Vec<DisplayInfo>,
    /// Per-channel degrade notes — "capture failed: …", "ax tree
    /// failed: …". Empty means every requested channel succeeded.
    pub warnings: Vec<String>,
}

/// Data a perception action returns — pull-perception payload
/// (WI-0019). Primitives only: `TurnResult` already serializes, so
/// nothing here may force `Frame`/`Bytes` derive cascades.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OutcomeData {
    /// Pulled frame — pre-encoded data-url + dims (PNG).
    Image {
        /// `data:image/png;base64,...` payload.
        data_url: String,
        /// Width in physical px.
        width: u32,
        /// Height in physical px.
        height: u32,
    },
    /// Agent-cursor position in canonical coords.
    Point {
        /// X coordinate.
        x: i32,
        /// Y coordinate.
        y: i32,
    },
    /// Free-text datum.
    Text(String),
}

/// Per-action result of an [`Computer::act`] batch call.
#[derive(Debug)]
pub struct Outcome {
    /// Index into the (filtered) batch executed.
    pub index: usize,
    /// Whether the action performed.
    pub ok: bool,
    /// Error detail when `ok` is false.
    pub error: Option<String>,
    /// Post-action screen diff, when the backend captured one.
    pub diff: Option<FrameDiff>,
    /// Pulled datum for perception actions (WI-0019).
    pub data: Option<OutcomeData>,
}

/// What a backend actually supports — the honest-degradation contract.
/// Wayland backends return partial sets; the session UI reads this to
/// explain what's real.
#[derive(Debug, Clone, Copy, Default)]
pub struct ComputerCaps {
    /// Screen capture available.
    pub capture: bool,
    /// Pointer synthesis available.
    pub input_pointer: bool,
    /// Keyboard synthesis available.
    pub input_keyboard: bool,
    /// Accessibility tree available.
    pub ax: bool,
    /// Overlay windowing available (always-on-top/click-through).
    pub overlay: bool,
    /// Global hotkey registration available.
    pub global_hotkey: bool,
}

/// The substrate contract. `act` takes the provider's batch — the
/// speculative-execution unit; per-action [`Outcome`]s come back in
/// batch order.
#[async_trait]
pub trait Computer: Send + Sync {
    /// Capture the requested observation channels.
    async fn observe(&self, hint: ObserveHint) -> crate::Result<Observation>;
    /// Execute a batch of actuation actions (overlay ops are routed away
    /// by the executor before this is called).
    async fn act(&self, batch: &ActionBatch) -> crate::Result<Vec<Outcome>>;
    /// Report this backend's real capabilities.
    fn capabilities(&self) -> ComputerCaps;
    /// Best-effort focused-application identity for safety-grant
    /// keying (`focused-app-*` ADRs). Lowercased platform app name;
    /// `None` when undeterminable — the session treats `None` as the
    /// documented `"*"` unknown sentinel and records no durable grant
    /// under it. Default impl: unknown.
    async fn focused_app(&self) -> Option<String> {
        None
    }
}
