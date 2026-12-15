//! Action dispatcher — routes a canonical `ActionBatch` between the
//! overlay surface and the substrate, and enforces the
//! stop-at-consequential contract (`context/decisions/executor-dispatch.md`).
//! The WI-5 safety gate consumes [`ExecRecord::NeedsReview`].

use crate::action::{Action, ActionBatch};
use crate::computer::Computer;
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
            ExecRecord::Executed { index, .. } | ExecRecord::NeedsReview { index, .. } => *index,
        }
    }
}

/// Dispatches canonical actions between the overlay and the substrate.
pub struct Executor<C: Computer, O: Overlay> {
    computer: C,
    overlay: O,
}

impl<C: Computer, O: Overlay> Executor<C, O> {
    /// Wrap a substrate + overlay pair.
    pub fn new(computer: C, overlay: O) -> Self {
        Self { computer, overlay }
    }

    /// Run a batch: overlay variants route to the overlay; everything
    /// else goes to the substrate in one `act` call. The first
    /// `consequential` action splits the batch — it and every later
    /// action return `NeedsReview` unexecuted.
    pub async fn run_batch(&self, batch: &ActionBatch) -> Vec<ExecRecord> {
        // Find the consequential boundary first.
        let stop = batch
            .actions
            .iter()
            .position(|a| a.consequential())
            .unwrap_or(batch.actions.len());

        // One record slot per action, filled in original order at the end.
        let mut slots: Vec<Option<ExecRecord>> = (0..batch.actions.len()).map(|_| None).collect();

        // Everything at/after the boundary is held for review.
        for (off, a) in batch.actions[stop..].iter().enumerate() {
            slots[stop + off] = Some(ExecRecord::NeedsReview {
                index: stop + off,
                action: a.clone(),
            });
        }

        // Dispatch the prefix: overlay ops inline, substrate ops batched.
        let mut substrate_batch = ActionBatch {
            schema_version: batch.schema_version,
            actions: Vec::new(),
        };
        let mut substrate_count = 0usize;

        for (i, action) in batch.actions[..stop].iter().enumerate() {
            match action {
                Action::Annotate(args) => {
                    slots[i] = Some(record(i, self.overlay.annotate(args).await));
                }
                Action::ClearAnnotations => {
                    slots[i] = Some(record(i, self.overlay.clear().await));
                }
                Action::PointerEmphasis(args) => {
                    slots[i] = Some(record(i, self.overlay.emphasize(&args.target).await));
                }
                Action::Unknown => {
                    slots[i] = Some(ExecRecord::Executed {
                        index: i,
                        ok: false,
                        error: Some("unknown action variant — tolerated, not executable".into()),
                    });
                }
                _ => {
                    substrate_batch.actions.push(action.clone());
                    substrate_count += 1;
                }
            }
        }

        if substrate_count > 0 {
            match self.computer.act(&substrate_batch).await {
                Ok(outcomes) => {
                    for (filtered_i, outcome) in outcomes.into_iter().enumerate() {
                        // Outcome.index is relative to the filtered batch;
                        // use it when present, position as fallback.
                        let rel = if outcome.index < substrate_count {
                            outcome.index
                        } else {
                            filtered_i
                        };
                        let original = prefix_index(&batch.actions[..stop], rel);
                        slots[original] = Some(ExecRecord::Executed {
                            index: original,
                            ok: outcome.ok,
                            error: outcome.error,
                        });
                    }
                }
                Err(e) => {
                    let msg = e.to_string();
                    for rel in 0..substrate_count {
                        let original = prefix_index(&batch.actions[..stop], rel);
                        slots[original] = Some(ExecRecord::Executed {
                            index: original,
                            ok: false,
                            error: Some(msg.clone()),
                        });
                    }
                }
            }
        }

        slots
            .into_iter()
            .map(|s| s.expect("every action recorded"))
            .collect()
    }
}

/// Map a filtered-batch index back to its original batch position:
/// the filtered batch is the prefix minus overlay/unknown entries.
fn prefix_index(prefix: &[Action], filtered: usize) -> usize {
    let mut seen = 0usize;
    for (i, a) in prefix.iter().enumerate() {
        let routed_away = matches!(
            a,
            Action::Annotate(_)
                | Action::ClearAnnotations
                | Action::PointerEmphasis(_)
                | Action::Unknown
        );
        if !routed_away {
            if seen == filtered {
                return i;
            }
            seen += 1;
        }
    }
    // Outcome indexes past the end — clamp to the last prefix slot.
    prefix.len().saturating_sub(1)
}

fn record(index: usize, r: anyhow::Result<()>) -> ExecRecord {
    match r {
        Ok(()) => ExecRecord::Executed {
            index,
            ok: true,
            error: None,
        },
        Err(e) => ExecRecord::Executed {
            index,
            ok: false,
            error: Some(e.to_string()),
        },
    }
}
