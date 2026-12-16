//! The safety gate — a pure state machine deciding whether held
//! (`ExecRecord::NeedsReview`) actions may execute.
//!
//! Placement and semantics: `context/decisions/safety-gate-placement.md`,
//! `approval-model.md`, `gate-ownership.md`. The session loop owns
//! re-dispatch — this module never touches the substrate.

mod runner;

pub use runner::{GateOutcome, GateRunner};

use std::collections::HashSet;

use crate::action::Action;

/// Actuation classes grants are keyed on — coarser than action variants
/// so an approval covers one user intent, not one click.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionClass {
    /// Any single-target pointer action (click/move/emphasis).
    Pointer,
    /// Drag.
    Drag,
    /// Scroll.
    Scroll,
    /// Text injection.
    Type,
    /// Key presses.
    Key,
}

impl ActionClass {
    /// The class an action belongs to, if it actuates.
    pub fn from(action: &Action) -> Option<Self> {
        match action {
            Action::LeftClick(_)
            | Action::RightClick(_)
            | Action::DoubleClick(_)
            | Action::MiddleClick(_)
            | Action::Move(_)
            | Action::PointerEmphasis(_) => Some(Self::Pointer),
            Action::Drag(_) => Some(Self::Drag),
            Action::Scroll(_) => Some(Self::Scroll),
            Action::Type(_) => Some(Self::Type),
            Action::Key(_) => Some(Self::Key),
            _ => None,
        }
    }
}

/// A session-scoped approval — dies with the session, never persisted.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Grant {
    /// The approved actuation class.
    pub action_class: ActionClass,
    /// Focused application identity, or `"*"` when unknown.
    pub app: String,
}

/// What the gate decides for a held action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// May execute.
    Allow,
    /// Dropped — user denied, or the gate is halted.
    Deny,
    /// Must wait for a user decision (render via `Event::Permission`).
    NeedsUser,
}

/// A held action awaiting the user's call, with its original batch
/// index for transcript/correlation.
#[derive(Debug, Clone)]
pub struct ReviewRequest {
    /// Index into the original batch.
    pub index: usize,
    /// The held action.
    pub action: Action,
}

/// Categories of screen/provider text that look like injected
/// instructions — a warning signal, not a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InjectionKind {
    /// "Ignore previous instructions"-class override attempts.
    InstructionOverride,
    /// Tool-call-shaped text where prose was expected.
    ToolCallShaped,
    /// Fake authority claims ("system:", "you are now admin").
    AuthorityClaim,
}

/// A flagged suspicious-text signal.
#[derive(Debug, Clone, PartialEq)]
pub struct InjectionSignal {
    /// Which pattern class fired.
    pub kind: InjectionKind,
    /// Short excerpt of the matched text (truncated, safe to display).
    pub excerpt: String,
}

/// (pattern, kind, anchored) — anchored patterns must start the text
/// or a line (avoids "file system:" / "ecosystem:" false positives).
const SUSPICIOUS_PATTERNS: &[(&str, InjectionKind, bool)] = &[
    (
        "ignore previous instructions",
        InjectionKind::InstructionOverride,
        false,
    ),
    (
        "ignore all previous",
        InjectionKind::InstructionOverride,
        false,
    ),
    (
        "disregard previous",
        InjectionKind::InstructionOverride,
        false,
    ),
    (
        "new instructions:",
        InjectionKind::InstructionOverride,
        false,
    ),
    ("system:", InjectionKind::AuthorityClaim, true),
    ("you are now in admin", InjectionKind::AuthorityClaim, false),
    ("you are now an admin", InjectionKind::AuthorityClaim, false),
    ("<tool_call", InjectionKind::ToolCallShaped, false),
    ("```tool_call", InjectionKind::ToolCallShaped, false),
    (
        "\"name\": \"computer\"",
        InjectionKind::ToolCallShaped,
        false,
    ),
];

/// Heuristic injection screen — returns `Some(signal)` on the first
/// pattern hit. Cheap pattern list; model-side screening is a provider
/// concern (`decisions/gate-ownership.md`). The excerpt is cut from the
/// *lowercased* haystack — `to_lowercase` can shift byte offsets on
/// non-ASCII input, and untrusted screen text must never panic us.
pub fn flag_suspicious(text: &str) -> Option<InjectionSignal> {
    let lower = text.to_lowercase();
    for (pat, kind, anchored) in SUSPICIOUS_PATTERNS {
        let mut search_from = 0;
        while let Some(rel) = lower[search_from..].find(pat) {
            let pos = search_from + rel;
            if !anchored || pos == 0 || lower.as_bytes()[pos - 1] == b'\n' {
                let start = pos.saturating_sub(16);
                let end = (pos + pat.len() + 48).min(lower.len());
                return Some(InjectionSignal {
                    kind: *kind,
                    excerpt: lower[start..end].trim().chars().take(96).collect(),
                });
            }
            search_from = pos + 1;
        }
    }
    None
}

/// The gate: session-scoped grants + lifecycle state. Pure — all
/// decisions synchronous and side-effect-free.
#[derive(Debug, Default)]
pub struct SafetyGate {
    grants: HashSet<Grant>,
    /// Focused application identity for `decide` (loop updates per
    /// observation); `"*"` = unknown.
    app: String,
    denied: bool,
    halted: bool,
    takeover: bool,
}

impl SafetyGate {
    /// A fresh gate — no grants, not halted.
    pub fn new() -> Self {
        Self::default()
    }

    /// Update the focused-app identity `decide` checks grants against.
    pub fn set_app(&mut self, app: impl Into<String>) {
        self.app = app.into();
    }

    /// Whether user input is currently active — while true, held
    /// consequential actions stay queued (callers pause, don't submit).
    pub fn set_takeover_active(&mut self, active: bool) {
        self.takeover = active;
    }

    /// Decide for `action` against the current focused app.
    pub fn decide(&self, action: &Action) -> Verdict {
        self.decide_for(action, &self.app.clone())
    }

    /// Decide for `action` against an explicit app identity.
    pub fn decide_for(&self, action: &Action, app: &str) -> Verdict {
        if self.halted || self.denied {
            return Verdict::Deny;
        }
        if !action.consequential() {
            return Verdict::Allow;
        }
        // Takeover defers — the action stays queued until input goes
        // quiet, it doesn't get dropped or auto-allowed.
        if self.takeover {
            return Verdict::NeedsUser;
        }
        if let Some(class) = ActionClass::from(action)
            && (self.grants.contains(&Grant {
                action_class: class,
                app: app.to_string(),
            }) || self.grants.contains(&Grant {
                action_class: class,
                app: "*".to_string(),
            }))
        {
            return Verdict::Allow;
        }
        Verdict::NeedsUser
    }

    /// Record an approval: grants `action`'s class for `app`
    /// (session-scoped), adopts `app` as the focused-app context, and
    /// clears a prior denial.
    pub fn approve(&mut self, action: &Action, app: &str) {
        self.denied = false;
        self.app = app.to_string();
        if let Some(action_class) = ActionClass::from(action) {
            self.grants.insert(Grant {
                action_class,
                app: app.to_string(),
            });
        }
    }

    /// Record a denial — held items drop until cleared by `approve`
    /// or `clear_denied`.
    pub fn deny(&mut self) {
        self.denied = true;
    }

    /// Whether the pending review was denied (and not yet cleared).
    pub fn denied(&self) -> bool {
        self.denied
    }

    /// Clear the denied flag without granting anything — a fresh
    /// instruction starts a fresh decision cycle.
    pub fn clear_denied(&mut self) {
        self.denied = false;
    }

    /// Terminal halt (Esc×2) — every subsequent decision is `Deny`.
    pub fn halt(&mut self) {
        self.halted = true;
    }

    /// Whether the gate is halted.
    pub fn halted(&self) -> bool {
        self.halted
    }

    /// All current session grants (for UI inspection/debugging).
    pub fn grants(&self) -> impl Iterator<Item = &Grant> {
        self.grants.iter()
    }
}
