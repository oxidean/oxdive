//! `GateRunner` — applies the gate to executor output. Consumes
//! `ExecRecord`s, returns what ran, what needs the user, and the
//! approved tail the session loop resubmits (`gate-ownership.md`).

use crate::action::ActionBatch;
use crate::executor::ExecRecord;

use super::{ReviewRequest, SafetyGate, Verdict};

/// The result of running records through the gate.
#[derive(Debug)]
pub struct GateOutcome {
    /// Records that already executed (or were control-plane ops) —
    /// passed through unchanged for the transcript.
    pub executed: Vec<ExecRecord>,
    /// The held action needing a user decision — at most one: the
    /// first unresolved item (SkyDive asks one question at a time).
    pub review: Vec<ReviewRequest>,
    /// Held actions the gate allows *before* the review item — the
    /// loop may resubmit this to `Executor::run_batch` immediately;
    /// preserves original order.
    pub approved_tail: ActionBatch,
    /// Held actions after the review item — the loop keeps these and
    /// resubmits `[approved action] + pending_tail` once the user
    /// decides; order is preserved across the review boundary.
    pub pending_tail: Vec<crate::action::Action>,
    /// Held actions dropped by a denied/halted gate — the loop must
    /// surface this to the provider as a `Denied` steer (never silent).
    pub dropped: Vec<crate::action::Action>,
}

/// Stateless processor — the gate holds all state.
pub struct GateRunner;

impl GateRunner {
    /// Run `records` through `gate` for focused app `app`.
    ///
    /// - `Executed`/`Control` → `executed`.
    /// - `NeedsReview` → `decide_for`: `Allow` → `approved_tail`;
    ///   first `NeedsUser` → `review` (at most one); later held items →
    ///   `pending_tail`; `Deny` → dropped.
    /// - A denied or halted gate drops all held actions and emits no
    ///   review requests (denial isn't re-asked, halt is terminal).
    pub fn process(records: Vec<ExecRecord>, gate: &SafetyGate, app: &str) -> GateOutcome {
        let mut out = GateOutcome {
            executed: Vec::new(),
            review: Vec::new(),
            approved_tail: ActionBatch::default(),
            pending_tail: Vec::new(),
            dropped: Vec::new(),
        };
        let mut review_open = false;
        for rec in records {
            match rec {
                ExecRecord::NeedsReview { index, action } => {
                    if gate.denied() || gate.halted() {
                        out.dropped.push(action);
                        continue;
                    }
                    if review_open {
                        out.pending_tail.push(action);
                        continue;
                    }
                    match gate.decide_for(&action, app) {
                        Verdict::Allow => out.approved_tail.actions.push(action),
                        Verdict::NeedsUser => {
                            out.review.push(ReviewRequest { index, action });
                            review_open = true;
                        }
                        Verdict::Deny => out.dropped.push(action),
                    }
                }
                other => out.executed.push(other),
            }
        }
        out
    }
}
