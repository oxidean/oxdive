//! Scripted session/UI doubles shared by `session` unit tests and the
//! `e2e_` display suite. `#[cfg(test)]`-gated in `main.rs` — never ships.
//!
//! Journals are `Arc`-shared so the boxed session/sink inside a
//! `SessionLoop` stays inspectable from the test.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use oxdive_core::action::{Action, ActionBatch, SCHEMA_VERSION};
use oxdive_core::provider::{Event, Prompt, Session, SessionStatus};
use oxdive_core::safety::ReviewRequest;
use tokio::sync::mpsc;

use crate::session::UiSink;

/// Events-channel capacity — sacred events must never block a scripted
/// wave (executor-dispatch ADR).
pub const EVENTS_CAP: usize = 256;

/// What a [`ScriptedSession`] was asked to do — shared via `Arc` so the
/// boxed session inside the loop stays inspectable.
#[derive(Default)]
pub struct Journal {
    /// (text, result summaries) per prompt.
    pub prompts: Mutex<Vec<(String, Vec<String>)>>,
    /// Observation facts per prompt — parallel to `prompts` (same order,
    /// same count). The e2e suite's real-frame assertion surface.
    pub observations: Mutex<Vec<ObsFacts>>,
    /// Perception data per prompt's results — parallel to `prompts`
    /// (WI-0019 assertion surface).
    pub result_data: Mutex<Vec<Vec<oxdive_core::computer::OutcomeData>>>,
    /// Steer texts the loop forwarded.
    pub steers: Mutex<Vec<String>>,
    /// Whether `cancel()` was invoked.
    pub cancelled: Mutex<bool>,
}

/// Observation facts extracted from a [`Prompt`] — booleans/dimensions
/// only; asserting pixel content is a substrate test's job.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ObsFacts {
    /// A frame was attached to the prompt's observation.
    pub has_frame: bool,
    /// Frame width in px (0 when absent).
    pub frame_w: u32,
    /// Frame height in px (0 when absent).
    pub frame_h: u32,
    /// An AX tree was attached.
    pub has_ax: bool,
}

/// Scripted session — each `prompt` pops the next event wave into the
/// channel; steers/cancels/prompts are journaled.
pub struct ScriptedSession {
    script: Mutex<VecDeque<(u64, Vec<Event>)>>,
    journal: Arc<Journal>,
    tx: mpsc::Sender<Event>,
    rx: Mutex<Option<mpsc::Receiver<Event>>>,
}

impl ScriptedSession {
    pub fn new(script: Vec<Vec<Event>>) -> (Self, Arc<Journal>) {
        Self::timed(script.into_iter().map(|w| (0, w)).collect())
    }

    /// `(delay_ms, wave)` — a wave lands after the delay, letting tests
    /// order provider events against input events.
    pub fn timed(script: Vec<(u64, Vec<Event>)>) -> (Self, Arc<Journal>) {
        let (tx, rx) = mpsc::channel(EVENTS_CAP);
        let journal = Arc::new(Journal::default());
        (
            Self {
                script: Mutex::new(script.into()),
                journal: journal.clone(),
                tx,
                rx: Mutex::new(Some(rx)),
            },
            journal,
        )
    }
}

#[async_trait]
impl Session for ScriptedSession {
    async fn prompt(&self, p: Prompt) -> oxdive_core::Result<()> {
        let facts = p
            .observation
            .as_ref()
            .map(|o| ObsFacts {
                has_frame: o.frame.is_some(),
                frame_w: o.frame.as_ref().map(|f| f.width).unwrap_or(0),
                frame_h: o.frame.as_ref().map(|f| f.height).unwrap_or(0),
                has_ax: o.ax.is_some(),
            })
            .unwrap_or_default();
        let (summaries, data): (Vec<String>, Vec<Vec<oxdive_core::computer::OutcomeData>>) = p
            .results
            .unwrap_or_default()
            .into_iter()
            .map(|r| (r.summary, r.data))
            .unzip();
        {
            let mut j = self.journal.prompts.lock().unwrap();
            j.push((p.text.clone(), summaries));
            self.journal.observations.lock().unwrap().push(facts);
            let mut flat = Vec::new();
            flat.extend(data.into_iter().flatten());
            self.journal.result_data.lock().unwrap().push(flat);
        }
        // Pop under the guard, drop it, then send — a guard held across
        // .await makes the future non-Send.
        let wave = self.script.lock().unwrap().pop_front();
        if let Some((delay, wave)) = wave {
            if delay > 0 {
                // Spawned so prompt() returns immediately — the loop
                // reaches select() before this wave lands.
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(delay)).await;
                    for ev in wave {
                        let _ = tx.send(ev).await;
                    }
                });
            } else {
                for ev in wave {
                    let _ = self.tx.send(ev).await;
                }
            }
        }
        Ok(())
    }
    async fn steer(&self, text: String) -> oxdive_core::Result<()> {
        self.journal.steers.lock().unwrap().push(text);
        Ok(())
    }
    async fn cancel(&self) -> oxdive_core::Result<()> {
        *self.journal.cancelled.lock().unwrap() = true;
        Ok(())
    }
    fn take_events(&mut self) -> Option<mpsc::Receiver<Event>> {
        self.rx.lock().unwrap().take()
    }
}

/// What the UI surfaced — shared so the moved-in sink stays inspectable.
#[derive(Default)]
pub struct UiJournal {
    /// Stringified actions the review path showed (legacy asserts).
    pub questions: Mutex<Vec<String>>,
    /// The typed `ReviewRequest`s — index + action clone (e2e asserts).
    pub reviews: Mutex<Vec<ReviewRequest>>,
    /// `ask()` questions.
    pub asks: Mutex<Vec<String>>,
    /// Status transitions.
    pub statuses: Mutex<Vec<SessionStatus>>,
    /// `warn()` lines.
    pub warns: Mutex<Vec<String>>,
    /// `chunk()` text lines.
    pub chunks: Mutex<Vec<String>>,
}

/// `UiSink` whose `review` pops scripted decisions and journals every
/// `ReviewRequest` — the gate-held-before-actuation assert surface.
pub struct ScriptedUi {
    answers: Mutex<VecDeque<bool>>,
    journal: Arc<UiJournal>,
    park: bool,
}

impl ScriptedUi {
    /// Eight approvals — covers any reasonable batch tail.
    pub fn approving() -> (Self, Arc<UiJournal>) {
        Self::decisions(vec![true; 8])
    }

    /// One denial — drain-then-false default keeps tails denying too.
    pub fn denying() -> (Self, Arc<UiJournal>) {
        Self::decisions(vec![false])
    }

    /// Review/ask park forever — models a user who never answers;
    /// used with the halt chord to prove interruptibility.
    pub fn parking() -> (Self, Arc<UiJournal>) {
        let j = Arc::new(UiJournal::default());
        (
            Self {
                answers: Mutex::new(VecDeque::new()),
                journal: j.clone(),
                park: true,
            },
            j,
        )
    }

    /// Explicit decision script — `pop_front`, default `false` when
    /// drained (a missed script entry fails closed, not open).
    pub fn decisions(decisions: Vec<bool>) -> (Self, Arc<UiJournal>) {
        let j = Arc::new(UiJournal::default());
        (
            Self {
                answers: Mutex::new(decisions.into()),
                journal: j.clone(),
                park: false,
            },
            j,
        )
    }
}

#[async_trait]
impl UiSink for ScriptedUi {
    async fn review(&mut self, req: &ReviewRequest) -> bool {
        self.journal
            .questions
            .lock()
            .unwrap()
            .push(format!("{:?}", req.action));
        self.journal.reviews.lock().unwrap().push(req.clone());
        if self.park {
            std::future::pending::<bool>().await
        } else {
            self.answers.lock().unwrap().pop_front().unwrap_or(false)
        }
    }
    async fn ask(&mut self, question: &str) -> String {
        self.journal.asks.lock().unwrap().push(question.to_string());
        if self.park {
            std::future::pending::<String>().await
        } else {
            "the answer".into()
        }
    }
    fn chunk(&mut self, text: &str) {
        self.journal.chunks.lock().unwrap().push(text.to_string());
    }
    fn status(&mut self, status: SessionStatus) {
        self.journal.statuses.lock().unwrap().push(status);
    }
    fn warn(&mut self, msg: &str) {
        self.journal.warns.lock().unwrap().push(msg.to_string());
    }
}

/// `Event::ActionBatch` shorthand for scripted waves.
pub fn batch(actions: Vec<Action>) -> Event {
    Event::ActionBatch(ActionBatch {
        schema_version: SCHEMA_VERSION,
        actions,
    })
}
