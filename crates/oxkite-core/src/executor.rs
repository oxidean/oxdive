//! Action dispatcher — routes a canonical `ActionBatch` between the
//! overlay surface and the substrate, and enforces the
//! stop-at-consequential contract (`context/decisions/executor-dispatch.md`).
//! The WI-5 safety gate consumes [`ExecRecord::NeedsReview`].

use crate::Result;
use crate::action::{Action, ActionBatch};
use crate::computer::{Computer, FrameDiff, Outcome};
use crate::overlay::Overlay;

/// Per-action result of [`Executor::run_batch`], aligned to batch index.
#[derive(Debug)]
pub enum ExecRecord {
    /// The action reached the substrate (or overlay) and produced a result.
    Executed {
        /// Index into the original batch.
        index: usize,
        /// Whether it performed.
        ok: bool,
        /// Error detail when `ok` is false.
        error: Option<String>,
        /// Post-action screen diff the backend returned, if any.
        diff: Option<FrameDiff>,
        /// Pulled perception datum, when the action produced one
        /// (WI-0019).
        data: Option<crate::computer::OutcomeData>,
    },
    /// A control-plane action (`AskUser`, `Done`) — never sent to the
    /// substrate; the session loop consumes it.
    Control {
        /// Index into the original batch.
        index: usize,
        /// The control action.
        action: Action,
    },
    /// Held at the safety-gate boundary — the action (and everything
    /// after it in the batch) did not execute. WI-0005's gate consumes
    /// this to render review UX.
    NeedsReview {
        /// Index into the original batch.
        index: usize,
        /// The held action.
        action: Action,
    },
}

impl ExecRecord {
    /// Index into the original batch this record answers for.
    pub fn index(&self) -> usize {
        match self {
            ExecRecord::Executed { index, .. }
            | ExecRecord::Control { index, .. }
            | ExecRecord::NeedsReview { index, .. } => *index,
        }
    }
}

/// Dispatches canonical actions between the overlay and the substrate,
/// preserving batch order.
pub struct Executor<C: Computer, O: Overlay> {
    computer: C,
    overlay: O,
}

impl<C: Computer, O: Overlay> Executor<C, O> {
    /// Wrap a substrate + overlay pair.
    pub fn new(computer: C, overlay: O) -> Self {
        Self { computer, overlay }
    }

    /// Access the overlay for session-level cues (`set_actuating`) that
    /// aren't batch-routed actions.
    pub fn overlay(&self) -> &O {
        &self.overlay
    }

    /// Borrow the substrate — the session loop needs `observe()` between
    /// batches (`session-loop-ownership` ADR).
    pub fn computer(&self) -> &C {
        &self.computer
    }

    /// Run a batch preserving emission order. Contiguous substrate-bound
    /// actions accumulate into one `act` call; the segment is flushed
    /// before the next overlay/control op, so temporal order matches
    /// batch order. The first `consequential` action splits the batch —
    /// it and every later action return `NeedsReview` unexecuted.
    ///
    /// Outcome mapping is **positional**: the i-th [`Outcome`] answers the
    /// i-th action submitted to that `act` call. Missing outcomes produce
    /// fail-safe error records; extra outcomes are dropped.
    pub async fn run_batch(&self, batch: &ActionBatch) -> Vec<ExecRecord> {
        let stop = batch
            .actions
            .iter()
            .position(|a| a.consequential())
            .unwrap_or(batch.actions.len());
        self.run_inner(batch, stop).await
    }

    /// Run a batch the gate already vetted — no consequential split.
    /// The session loop calls this for `GateOutcome.approved_tail` and
    /// user-approved resubmissions; feeding them back through
    /// [`run_batch`](Self::run_batch) would re-hold them forever.
    pub async fn run_approved(&self, batch: &ActionBatch) -> Vec<ExecRecord> {
        self.run_inner(batch, batch.actions.len()).await
    }

    async fn run_inner(&self, batch: &ActionBatch, stop: usize) -> Vec<ExecRecord> {
        let mut slots: Vec<Option<ExecRecord>> = (0..batch.actions.len()).map(|_| None).collect();
        for (off, a) in batch.actions[stop..].iter().enumerate() {
            slots[stop + off] = Some(ExecRecord::NeedsReview {
                index: stop + off,
                action: a.clone(),
            });
        }

        // Segmented dispatch: pending substrate ops accumulate, flush at
        // each overlay/control boundary and at the end.
        let mut pending: Vec<Action> = Vec::new();
        let mut pending_idx: Vec<usize> = Vec::new();

        for (i, action) in batch.actions[..stop].iter().enumerate() {
            match action {
                Action::Annotate(args) => {
                    self.flush(&mut slots, &mut pending, &mut pending_idx).await;
                    slots[i] = Some(record(i, self.overlay.annotate(args).await));
                }
                Action::ClearAnnotations => {
                    self.flush(&mut slots, &mut pending, &mut pending_idx).await;
                    slots[i] = Some(record(i, self.overlay.clear().await));
                }
                Action::PointerEmphasis(args) => {
                    self.flush(&mut slots, &mut pending, &mut pending_idx).await;
                    slots[i] = Some(record(i, self.overlay.emphasize(&args.target).await));
                }
                // Control-plane: AskUser/Done never reach the substrate —
                // the session loop reads these records.
                Action::AskUser { .. } | Action::Done { .. } => {
                    self.flush(&mut slots, &mut pending, &mut pending_idx).await;
                    slots[i] = Some(ExecRecord::Control {
                        index: i,
                        action: action.clone(),
                    });
                }
                Action::Unknown => {
                    self.flush(&mut slots, &mut pending, &mut pending_idx).await;
                    slots[i] = Some(ExecRecord::Executed {
                        index: i,
                        ok: false,
                        error: Some("unknown action variant — tolerated, not executable".into()),
                        diff: None,
                        data: None,
                    });
                }
                // RequestPermission is always consequential (held above).
                _ => {
                    pending.push(action.clone());
                    pending_idx.push(i);
                }
            }
        }
        self.flush(&mut slots, &mut pending, &mut pending_idx).await;

        slots
            .into_iter()
            .map(|s| s.expect("every action recorded"))
            .collect()
    }

    /// Execute the accumulated substrate segment and map outcomes back
    /// to original batch positions positionally.
    async fn flush(
        &self,
        slots: &mut [Option<ExecRecord>],
        pending: &mut Vec<Action>,
        pending_idx: &mut Vec<usize>,
    ) {
        if pending.is_empty() {
            return;
        }
        let seg = ActionBatch {
            schema_version: crate::action::SCHEMA_VERSION,
            actions: std::mem::take(pending),
        };
        let idx = std::mem::take(pending_idx);
        match self.computer.act(&seg).await {
            Ok(outcomes) => {
                let returned = outcomes.len();
                for (pos, outcome) in outcomes.into_iter().enumerate() {
                    if pos >= idx.len() {
                        break; // extra outcomes dropped
                    }
                    let Outcome {
                        ok,
                        error,
                        diff,
                        index: _,
                        data,
                    } = outcome;
                    slots[idx[pos]] = Some(ExecRecord::Executed {
                        index: idx[pos],
                        ok,
                        error,
                        diff,
                        data,
                    });
                }
                // Missing outcomes → fail-safe error records, not a panic.
                for &i in idx.iter().skip(returned.min(idx.len())) {
                    slots[i] = Some(ExecRecord::Executed {
                        index: i,
                        ok: false,
                        error: Some("substrate returned no outcome for this action".into()),
                        diff: None,
                        data: None,
                    });
                }
            }
            Err(e) => {
                let msg = e.to_string();
                for i in idx {
                    slots[i] = Some(ExecRecord::Executed {
                        index: i,
                        ok: false,
                        error: Some(msg.clone()),
                        diff: None,
                        data: None,
                    });
                }
            }
        }
    }
}

fn record(index: usize, r: Result<()>) -> ExecRecord {
    match r {
        Ok(()) => ExecRecord::Executed {
            index,
            ok: true,
            error: None,
            diff: None,
            data: None,
        },
        Err(e) => ExecRecord::Executed {
            index,
            ok: false,
            error: Some(e.to_string()),
            diff: None,
            data: None,
        },
    }
}
