//! Canonical action protocol — oxkite's `computer.commands` equivalent.
//!
//! One schema consumed by every provider adapter (OpenAI `tools[]`, MCP
//! tool defs, GUI-model parse targets), the executor, and the overlay
//! subsystem. See `context/decisions/action-protocol.md`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Current canonical schema version. Bump on any breaking variant change.
pub const SCHEMA_VERSION: u32 = 1;

/// Provider-visible execution envelope — also the executor's speculative
/// unit. Mirrors providers that emit batched `actions[]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ActionBatch {
    /// Schema version the emitting provider wrote against.
    pub schema_version: u32,
    /// Actions in emission order.
    pub actions: Vec<Action>,
}

impl Default for ActionBatch {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            actions: Vec::new(),
        }
    }
}

/// A point in canonical coordinates: physical pixels on a given display.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Point {
    /// Display index from [`crate::computer::Observation::displays`].
    pub display_id: u32,
    /// Physical-pixel X coordinate.
    pub x: i32,
    /// Physical-pixel Y coordinate.
    pub y: i32,
}

/// An axis-aligned rectangle in canonical coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Rect {
    /// Left edge, physical px.
    pub x: i32,
    /// Top edge, physical px.
    pub y: i32,
    /// Width, physical px.
    pub w: u32,
    /// Height, physical px.
    pub h: u32,
}

/// A re-resolvable accessibility-element reference — never a raw handle
/// (AX handles are ephemeral and unserializable). Executors resolve the
/// selector via `xa11y` locators and validate coords against bounds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AxSelector {
    /// AX role ("button", "textfield", ...).
    pub role: String,
    /// Accessible name, when known.
    pub name: Option<String>,
    /// Ancestor path of roles for disambiguation (root→parent order).
    pub path: Option<Vec<String>>,
    /// Last-known bounds — used to validate before acting.
    pub bounds_hint: Option<Rect>,
}

/// Pointer-action target: pixels or a re-resolvable AX selector.
/// Untagged — variants try in order, so a payload carrying `role` wins
/// `Ax` even when stray `x`/`y` fields are present (a merged payload is
/// more likely a selector than a point); `Point` requires x/y.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Target {
    /// Accessibility-selector target — preferred when resolvable.
    Ax(AxSelector),
    /// Physical-pixel point on a display.
    Point {
        /// Display index (defaults to primary, 0).
        #[serde(default)]
        display_id: u32,
        /// Physical-pixel X.
        x: i32,
        /// Physical-pixel Y.
        y: i32,
    },
}

/// Keyboard modifier keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Modifier {
    /// Control.
    #[serde(alias = "control")]
    Ctrl,
    /// Alt / Option.
    #[serde(alias = "option")]
    Alt,
    /// Shift.
    Shift,
    /// Meta: Cmd on macOS, Super/Win elsewhere.
    #[serde(alias = "cmd", alias = "super", alias = "win", alias = "command")]
    Meta,
}

/// Shared payload for single-target pointer actions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PointerArgs {
    /// Where the pointer acts.
    pub target: Target,
    /// Whether the action needs safety-gate review before executing.
    #[serde(default)]
    pub consequential: bool,
}

/// `drag` payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DragArgs {
    /// Drag origin.
    pub from: Target,
    /// Drag destination.
    pub to: Target,
    /// Optional waypoints for curved paths.
    pub path: Option<Vec<Point>>,
    /// Safety-gate flag.
    #[serde(default)]
    pub consequential: bool,
}

/// `scroll` payload. `target` omitted scrolls at current pointer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ScrollArgs {
    /// Optional scroll target.
    pub target: Option<Target>,
    /// Horizontal delta (backend-defined units, lines or px).
    pub dx: i32,
    /// Vertical delta.
    pub dy: i32,
    /// Safety-gate flag.
    #[serde(default)]
    pub consequential: bool,
}

/// `type` payload — unicode text input.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TypeArgs {
    /// Text to inject (IME-safe path chosen by the backend).
    pub text: String,
    /// Safety-gate flag.
    #[serde(default)]
    pub consequential: bool,
}

/// `key` payload — a key plus modifiers. Deserialization is tolerant:
/// `"key": "ctrl+shift+t"` with empty `modifiers` parses the combo.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct KeyArgs {
    /// The key name (e.g. "enter", "t", "f4").
    pub key: String,
    /// Held modifiers.
    pub modifiers: Vec<Modifier>,
    /// Safety-gate flag.
    #[serde(default)]
    pub consequential: bool,
}

#[derive(Deserialize)]
struct KeyWire {
    key: String,
    #[serde(default)]
    modifiers: Vec<Modifier>,
    #[serde(default)]
    consequential: bool,
}

impl<'de> Deserialize<'de> for KeyArgs {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let w = KeyWire::deserialize(d)?;
        if w.key.is_empty() {
            return Err(serde::de::Error::custom("empty key"));
        }
        // Combo parsing only when the payload looks like a combo: "+" alone
        // is the literal plus key; a single non-empty segment is a literal
        // key (so "ctrl+" stays expressible rather than silently empty).
        if w.modifiers.is_empty() && w.key.contains('+') && w.key != "+" {
            let parts: Vec<String> = w
                .key
                .split('+')
                .map(|s| s.trim().to_lowercase())
                .filter(|s| !s.is_empty())
                .collect();
            if parts.len() >= 2 {
                let mut modifiers = Vec::new();
                for p in &parts[..parts.len() - 1] {
                    let m: Modifier = serde_json::from_value(serde_json::Value::String(p.clone()))
                        .map_err(|_| serde::de::Error::custom(format!("unknown modifier {p:?}")))?;
                    modifiers.push(m);
                }
                let key = parts[parts.len() - 1].clone();
                return Ok(KeyArgs {
                    key,
                    modifiers,
                    consequential: w.consequential,
                });
            }
        }
        Ok(KeyArgs {
            key: w.key,
            modifiers: w.modifiers,
            consequential: w.consequential,
        })
    }
}

/// Annotation shapes the overlay can draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnnotateKind {
    /// An arrow/caret pointing at the target.
    Pointer,
    /// A circle around the target.
    Circle,
    /// A freehand stroke through waypoints.
    Draw,
    /// A text label at the target.
    Text,
}

/// `annotate` payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AnnotateArgs {
    /// Shape to draw.
    pub kind: AnnotateKind,
    /// What it points at / surrounds.
    pub target: Target,
    /// Optional time-to-live; overlay may persist until cleared.
    pub ttl_ms: Option<u64>,
    /// Label text (required for `text` kind, optional elsewhere).
    pub text: Option<String>,
}

/// The canonical action set — tagged on `"action"` in snake_case.
///
/// `#[serde(other)]` gives tolerance for variants a provider emits that
/// this build doesn't know: they deserialize to [`Action::Unknown`]
/// (adapters needing the raw payload must keep it pre-deserialization).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    /// Capture the current screen (model-pull perception).
    Screenshot,
    /// Report the agent cursor's position.
    CursorPosition,
    /// Pause execution for `ms` milliseconds.
    Wait {
        /// Duration.
        ms: u64,
    },
    /// Left-click at the target.
    LeftClick(PointerArgs),
    /// Right-click at the target.
    RightClick(PointerArgs),
    /// Double-click at the target.
    DoubleClick(PointerArgs),
    /// Middle-click at the target.
    MiddleClick(PointerArgs),
    /// Move the pointer without pressing.
    Move(PointerArgs),
    /// Drag from one target to another.
    Drag(DragArgs),
    /// Scroll at a target (or the pointer).
    Scroll(ScrollArgs),
    /// Inject unicode text.
    Type(TypeArgs),
    /// Press a key with modifiers.
    Key(KeyArgs),
    /// Draw an overlay annotation.
    Annotate(AnnotateArgs),
    /// Remove all overlay annotations.
    ClearAnnotations,
    /// Pulse the agent cursor at a target (attention cue).
    PointerEmphasis(PointerArgs),
    /// Ask the user a clarifying question (pauses execution).
    AskUser {
        /// The question shown in the bar.
        question: String,
    },
    /// Request review before a consequential action.
    RequestPermission {
        /// Why review is needed.
        reason: String,
    },
    /// Provider reports task completion.
    Done {
        /// Result summary for the transcript.
        #[serde(default)]
        summary: String,
    },
    /// Unrecognized variant — tolerated, never executed.
    #[serde(other)]
    Unknown,
}

/// Compact action-set enumeration for prompts that can't carry the
/// JSON schema (JsonPrompt mode — `jsonprompt-schema-enumeration`
/// ADR). The completeness test asserts every serde tag appears.
pub const ACTION_VARIANTS: &str = "wait{ms} | left_click{target} | right_click{target} | double_click{target} | middle_click{target} | move{target} | drag{from,to,path?} | scroll{target?,dx,dy} | type{text} | key{key,modifiers?} | annotate | pointer_emphasis{target} | clear_annotations | ask_user{question} | request_permission{reason} | screenshot | cursor_position | done{summary?} — target = ax selector {role,name?,path?,bounds_hint?} OR point {display_id,x,y}";

impl Action {
    /// Whether this variant actuates — drives a real input/device leg.
    /// Guide mode suppresses exactly this set
    /// (`context/decisions/guide-mode-enforcement.md`). `PointerEmphasis`
    /// is an overlay attention cue, not actuation.
    pub fn is_actuation(&self) -> bool {
        matches!(
            self,
            Action::LeftClick(_)
                | Action::RightClick(_)
                | Action::DoubleClick(_)
                | Action::MiddleClick(_)
                | Action::Move(_)
                | Action::Drag(_)
                | Action::Scroll(_)
                | Action::Type(_)
                | Action::Key(_)
        )
    }

    /// The on-screen target this action points at, when it has one.
    /// `Drag` anchors at its origin (`from`); `Scroll`'s target is
    /// optional; `Type`/`Key`/control/observation variants return `None`.
    pub fn target(&self) -> Option<&Target> {
        match self {
            Action::LeftClick(a)
            | Action::RightClick(a)
            | Action::DoubleClick(a)
            | Action::MiddleClick(a)
            | Action::Move(a)
            | Action::PointerEmphasis(a) => Some(&a.target),
            Action::Drag(a) => Some(&a.from),
            Action::Scroll(a) => a.target.as_ref(),
            Action::Annotate(a) => Some(&a.target),
            _ => None,
        }
    }

    /// Whether the safety gate must review this action before execution.
    /// `RequestPermission` is always consequential; actuation variants
    /// carry an explicit flag; observation/overlay/control are not.
    pub fn consequential(&self) -> bool {
        match self {
            Action::LeftClick(a)
            | Action::RightClick(a)
            | Action::DoubleClick(a)
            | Action::MiddleClick(a)
            | Action::Move(a)
            | Action::PointerEmphasis(a) => a.consequential,
            Action::Drag(a) => a.consequential,
            Action::Scroll(a) => a.consequential,
            Action::Type(a) => a.consequential,
            Action::Key(a) => a.consequential,
            Action::RequestPermission { .. } => true,
            _ => false,
        }
    }
}
