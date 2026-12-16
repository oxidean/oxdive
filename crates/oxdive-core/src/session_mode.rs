//! Session mode — `Do` actuates, `Guide` observes and annotates only.

use serde::{Deserialize, Serialize};

/// Whether a session may actuate. Selected at launch; immutable for the
/// session's lifetime (WI-10 owns any mid-session flip).
///
/// `Guide` sessions run the full observe→think loop but suppress every
/// actuation action before it reaches an input leg — see
/// `context/decisions/guide-mode-enforcement.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionMode {
    /// Full actuation — the agent operates its own cursor.
    #[default]
    Do,
    /// Annotate-only — the agent points and explains, the user acts.
    Guide,
}
