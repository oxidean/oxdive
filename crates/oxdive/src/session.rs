//! Session orchestration — drives observe→provider→execute on the
//! `oxdive-core` contracts (`context/decisions/session-loop-ownership.md`).
//!
//! `SessionLoop` is the one place substrate, executor, gate, provider
//! events, and global input events meet. Provider adapters stay pure
//! conversation state machines; everything desktop-side lives here.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use oxdive_core::action::{Action, ActionBatch, SCHEMA_VERSION, Target};
use oxdive_core::computer::{Computer, ObserveHint};
use oxdive_core::executor::{ExecRecord, Executor};
use oxdive_core::overlay::Overlay;
use oxdive_core::provider::{Event, Prompt, Session, SessionStatus, TurnResult};
use oxdive_core::safety::{GateRunner, ReviewRequest, SafetyGate, flag_suspicious};
use oxdive_core::{Error, Result};
use tokio::sync::mpsc;

use crate::computer::InputEvent;

/// First actuation-carrying target of a batch — feeds the overlay's
/// agent-indicator (`set_actuating`) so users see where the agent's
/// real pointer is working. Drag uses its destination.
fn first_target(batch: &ActionBatch) -> Option<Target> {
    use Action::*;
    for a in &batch.actions {
        let t = match a {
            LeftClick(p) | RightClick(p) | DoubleClick(p) | MiddleClick(p) | Move(p)
            | PointerEmphasis(p) => Some(&p.target),
            Drag(d) => Some(&d.to),
            Scroll(s) => s.target.as_ref(),
            Annotate(args) => Some(&args.target),
            _ => None,
        };
        if let Some(t) = t {
            return Some(t.clone());
        }
    }
    None
}

/// Quiet-time after the last real user input before a paused session
/// resumes (takeover-detection ADR).
#[cfg(not(test))]
const TAKEOVER_QUIET: Duration = Duration::from_secs(5);
#[cfg(test)]
const TAKEOVER_QUIET: Duration = Duration::from_millis(60);

/// What the loop asks of its UI surface. WI-6's surface is a console;
/// WI-3/4 replace it with the bar/overlay — the contract stays.
#[async_trait]
pub trait UiSink: Send {
    /// Render a held consequential action; `true` = approve.
    async fn review(&mut self, req: &ReviewRequest) -> bool;
    /// Render an `AskUser` question; returns the answer text.
    async fn ask(&mut self, question: &str) -> String;
    /// Transcript text from the provider.
    fn chunk(&mut self, text: &str);
    /// Lifecycle surface.
    fn status(&mut self, status: SessionStatus);
    /// Non-fatal warning (injection flags, degraded caps, drops).
    fn warn(&mut self, msg: &str);
}

/// stdin/stdout UI sink — WI-6's interim surface.
pub struct ConsoleSink;

#[async_trait]
impl UiSink for ConsoleSink {
    async fn review(&mut self, req: &ReviewRequest) -> bool {
        eprintln!(
            "[review] action #{}: {:?} — approve? [y/N]",
            req.index, req.action
        );
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line).is_err() {
            return false;
        }
        matches!(line.trim(), "y" | "Y" | "yes" | "YES")
    }

    async fn ask(&mut self, question: &str) -> String {
        eprintln!("[agent asks] {question}");
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        line.trim().to_string()
    }

    fn chunk(&mut self, text: &str) {
        eprintln!("{text}");
    }

    fn status(&mut self, status: SessionStatus) {
        eprintln!("[status] {status:?}");
    }

    fn warn(&mut self, msg: &str) {
        eprintln!("[warn] {msg}");
    }
}

/// Work held while the user is driving — order preserved.
enum HeldItem {
    Batch(ActionBatch),
    Permission(Box<Action>, String),
}

/// The agent loop. Owns every moving part except the provider's wire.
pub struct SessionLoop<C: Computer, O: Overlay, U: UiSink> {
    executor: Executor<C, O>,
    gate: SafetyGate,
    session: Box<dyn Session>,
    events: mpsc::Receiver<Event>,
    input_events: Option<mpsc::Receiver<InputEvent>>,
    ui: U,
    /// Whether the provider wants frames in observations (--vision).
    vision: bool,
    /// Results awaiting the next prompt — one per processed batch.
    pending_results: Vec<TurnResult>,
    /// Takeover pause state.
    last_activity: Option<Instant>,
    paused: bool,
    /// Batches/asks held while the user is driving.
    held: VecDeque<HeldItem>,
}

impl<C: Computer, O: Overlay, U: UiSink> SessionLoop<C, O, U> {
    pub fn new(
        computer: C,
        overlay: O,
        mut session: Box<dyn Session>,
        input_events: Option<mpsc::Receiver<InputEvent>>,
        ui: U,
        vision: bool,
    ) -> Result<Self> {
        let caps = computer.capabilities();
        if !caps.input_pointer && !caps.input_keyboard {
            return Err(Error::Unsupported(
                "no input capability — cannot drive the desktop".into(),
            ));
        }
        let executor = Executor::new(computer, overlay);
        let events = session
            .take_events()
            .ok_or_else(|| Error::Provider("take_events called twice".into()))?;
        Ok(Self {
            executor,
            gate: SafetyGate::new(),
            session,
            events,
            input_events,
            ui,
            vision,
            pending_results: Vec::new(),
            last_activity: None,
            paused: false,
            held: VecDeque::new(),
        })
    }

    /// Run the task to completion. Returns the terminal status.
    pub async fn run(&mut self, task: &str) -> Result<SessionStatus> {
        // A fresh instruction starts a fresh decision cycle.
        self.gate.clear_denied();
        let caps = self.executor.computer().capabilities();
        if !caps.capture {
            self.ui.warn("no screen capture — running AX/blind");
        }
        let obs = self
            .executor
            .computer()
            .observe(ObserveHint {
                frame: self.vision && caps.capture,
                ax: caps.ax,
            })
            .await
            .ok();
        self.session
            .prompt(Prompt {
                text: task.into(),
                observation: obs,
                results: None,
            })
            .await?;
        self.ui.status(SessionStatus::Listening);

        let mut quiet_tick = tokio::time::interval(Duration::from_millis(250));
        quiet_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            tokio::select! {
                ev = self.events.recv() => match ev {
                    Some(Event::ActionBatch(batch)) => {
                        if let Some(s) = self.on_batch(batch).await {
                            return Ok(s);
                        }
                    }
                    Some(Event::Chunk(t)) => {
                        if let Some(sig) = flag_suspicious(&t) {
                            self.ui.warn(&format!("injection-shaped text ({:?})", sig.kind));
                        }
                        self.ui.chunk(&t);
                    }
                    Some(Event::Permission { action, reason }) => {
                        self.on_permission(*action, reason).await;
                    }
                    Some(Event::Status(s)) => self.ui.status(s),
                    Some(Event::Done { summary }) => {
                        self.ui.chunk(&summary);
                        self.ui.status(SessionStatus::Done);
                        return Ok(SessionStatus::Done);
                    }
                    Some(Event::Error(e)) => {
                        self.ui.warn(&e);
                        self.ui.status(SessionStatus::Failed);
                        return Ok(SessionStatus::Failed);
                    }
                    None => return Ok(SessionStatus::Done),
                },
                ie = next_input(&mut self.input_events) => match ie {
                    InputEvent::Chord(1) => {
                        self.ui.warn("stop chord — halting");
                        let _ = self.session.cancel().await;
                        self.gate.halt();
                        self.ui.status(SessionStatus::Done);
                        return Ok(SessionStatus::Done);
                    }
                    // Other chords (summon = 0) belong to the bar (WI-4);
                    // pause is Activity-driven only.
                    InputEvent::Chord(_) => {}
                    InputEvent::Activity => {
                        self.last_activity = Some(Instant::now());
                        if !self.paused {
                            self.paused = true;
                            self.gate.set_takeover_active(true);
                            self.ui.status(SessionStatus::Paused);
                        }
                    }
                },
                _ = quiet_tick.tick(), if self.paused => {
                    // paused implies last_activity.is_some()
                    if self.last_activity.is_some_and(|t| t.elapsed() > TAKEOVER_QUIET) {
                        self.paused = false;
                        self.last_activity = None;
                        self.gate.set_takeover_active(false);
                        self.ui.status(SessionStatus::Listening);
                        // Drain everything held during the pause, in order.
                        while let Some(item) = self.held.pop_front() {
                            let s = match item {
                                HeldItem::Batch(b) => self.on_batch(b).await,
                                HeldItem::Permission(a, r) => {
                                    self.on_permission(*a, r).await;
                                    None
                                }
                            };
                            if let Some(s) = s {
                                return Ok(s);
                            }
                        }
                    }
                }
            }
        }
    }

    /// A provider-emitted batch → executor → gate → resubmit → results.
    /// Returns `Some(status)` when a `Done` control action lands — the
    /// outer loop must stop; `recv()` alone can't terminate since the
    /// provider holds the send side open.
    ///
    /// Results-channel contract: each provider batch produces exactly
    /// one `TurnResult` (results-channel ADR); denials/drops fold into
    /// its summary — the tool result is how the provider learns of
    /// them (never silent).
    async fn on_batch(&mut self, batch: ActionBatch) -> Option<SessionStatus> {
        if self.paused {
            self.held.push_back(HeldItem::Batch(batch));
            return None;
        }
        let mut current = batch;
        let mut acc = TurnAcc::default();
        let mut done: Option<String> = None;
        // Iterative resubmission per gate-ownership ADR.
        loop {
            let _ = self
                .executor
                .overlay()
                .set_actuating(first_target(&current).as_ref())
                .await;
            let records = self.executor.run_batch(&current).await;
            let _ = self.executor.overlay().set_actuating(None).await;
            let app = "desktop";
            let out = GateRunner::process(records, &self.gate, app);
            self.accumulate(&out.executed, &mut acc, &mut done).await;
            for a in &out.dropped {
                self.ui.warn("gate dropped a held action");
                acc.parts
                    .push(format!("dropped (gate denied/halted): {a:?}"));
                acc.ok = false;
            }
            // Gate-allowed held actions run now — `run_approved` skips
            // the consequential re-split that `run_batch` applies.
            if !out.approved_tail.actions.is_empty() {
                let _ = self
                    .executor
                    .overlay()
                    .set_actuating(first_target(&out.approved_tail).as_ref())
                    .await;
                let recs = self.executor.run_approved(&out.approved_tail).await;
                let _ = self.executor.overlay().set_actuating(None).await;
                self.accumulate(&recs, &mut acc, &mut done).await;
            }
            if let Some(req) = out.review.first() {
                // Review boundary — decide; on approve, run the vetted
                // action then continue the loop on `pending_tail` (still
                // unvetted → normal `run_batch` vetting).
                let approved = self.ui.review(req).await;
                if approved {
                    self.gate.approve(&req.action, app);
                    let one = ActionBatch {
                        schema_version: SCHEMA_VERSION,
                        actions: vec![req.action.clone()],
                    };
                    let _ = self
                        .executor
                        .overlay()
                        .set_actuating(first_target(&one).as_ref())
                        .await;
                    let recs = self.executor.run_approved(&one).await;
                    let _ = self.executor.overlay().set_actuating(None).await;
                    self.accumulate(&recs, &mut acc, &mut done).await;
                    if !out.pending_tail.is_empty() {
                        current = ActionBatch {
                            schema_version: SCHEMA_VERSION,
                            actions: out.pending_tail,
                        };
                        continue;
                    }
                } else {
                    self.gate.deny();
                    self.ui.warn("action denied — later actions dropped");
                    acc.ok = false;
                    acc.parts.push(format!("#{}: denied by user", req.index));
                    if !out.pending_tail.is_empty() {
                        acc.parts.push(format!(
                            "denied: {} pending action(s) dropped",
                            out.pending_tail.len()
                        ));
                    }
                }
            }
            if let Some(s) = done {
                self.ui.chunk(&s);
                self.ui.status(SessionStatus::Done);
                return Some(SessionStatus::Done);
            }
            // Settled — one TurnResult for the whole provider batch.
            if !acc.parts.is_empty() {
                self.pending_results.push(acc.into_result());
            }
            if !self.pending_results.is_empty() {
                let results = std::mem::take(&mut self.pending_results);
                let obs = self
                    .executor
                    .computer()
                    .observe(ObserveHint {
                        frame: self.vision && self.executor.computer().capabilities().capture,
                        ax: self.executor.computer().capabilities().ax,
                    })
                    .await
                    .ok();
                if let Err(e) = self
                    .session
                    .prompt(Prompt {
                        text: String::new(),
                        observation: obs,
                        results: Some(results),
                    })
                    .await
                {
                    self.ui.warn(&format!("results prompt failed: {e}"));
                    self.ui.status(SessionStatus::Failed);
                    return Some(SessionStatus::Failed);
                }
            }
            return None;
        }
    }

    /// Executed/control records → TurnResult accumulation + control
    /// extraction. Callers push ONE TurnResult per provider batch.
    async fn accumulate(
        &mut self,
        executed: &[ExecRecord],
        acc: &mut TurnAcc,
        done: &mut Option<String>,
    ) {
        for rec in executed {
            match rec {
                ExecRecord::Executed {
                    index,
                    ok: o,
                    error,
                    ..
                } => {
                    if !*o {
                        acc.ok = false;
                    }
                    acc.parts.push(match error {
                        Some(e) => format!("#{index}: error {e}"),
                        None => format!("#{index}: ok"),
                    });
                }
                ExecRecord::Control { index, action } => match action {
                    Action::Done { summary } => *done = Some(summary.clone()),
                    Action::AskUser { question } => {
                        let answer = self.ui.ask(question).await;
                        // The answer goes back inside this batch's tool
                        // result — the provider's one pending call stays
                        // answered by its own TurnResult.
                        acc.parts
                            .push(format!("#{index}: user answered \"{answer}\""));
                    }
                    _ => {}
                },
                ExecRecord::NeedsReview { .. } => {}
            }
        }
    }

    /// `Event::Permission` — same review path as a held gate action.
    async fn on_permission(&mut self, action: Action, reason: String) {
        if self.paused {
            self.held
                .push_back(HeldItem::Permission(Box::new(action), reason));
            return;
        }
        let req = ReviewRequest {
            index: 0,
            action: action.clone(),
        };
        self.ui
            .warn(&format!("provider requests permission: {reason}"));
        if self.ui.review(&req).await {
            self.gate.approve(&action, "desktop");
            // The provider re-emits the action post-approval.
            if let Err(e) = self.session.steer("approved — proceed".into()).await {
                self.ui.warn(&format!("steer failed: {e}"));
            }
        } else {
            self.ui.warn("permission denied");
            if let Err(e) = self.session.steer("permission denied by user".into()).await {
                self.ui.warn(&format!("steer failed: {e}"));
            }
        }
    }
}

/// One provider batch's accumulated turn result — parts + ok flag.
#[derive(Default)]
struct TurnAcc {
    parts: Vec<String>,
    ok: bool,
}

impl TurnAcc {
    fn into_result(self) -> TurnResult {
        TurnResult {
            call_id: String::new(), // adapter positional-pops its FIFO
            ok: self.ok,
            error: None,
            summary: self.parts.join(", "),
        }
    }
}

/// `select!` helper: a future that pends forever when there's no leg —
/// including a closed channel (a `None` recv must not hot-loop).
async fn next_input(rx: &mut Option<mpsc::Receiver<InputEvent>>) -> InputEvent {
    match rx {
        Some(r) => match r.recv().await {
            Some(ie) => ie,
            None => std::future::pending().await, // sender dropped — leg dead
        },
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxdive_core::action::{Action, ActionBatch, PointerArgs, Target, TypeArgs};
    use oxdive_core::fake::{FakeComputer, FakeOverlay};
    use oxdive_core::provider::Session;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    /// Journals the test asserts on — shared via Arc so the boxed
    /// session inside the loop stays inspectable.
    #[derive(Default)]
    struct Journal {
        /// (text, result summaries) per prompt.
        prompts: Mutex<Vec<(String, Vec<String>)>>,
        steers: Mutex<Vec<String>>,
        cancelled: Mutex<bool>,
    }

    /// Scripted session — each `prompt` pops the next event wave into
    /// the channel; steers/cancels/prompts are journaled.
    struct ScriptedSession {
        script: Mutex<VecDeque<(u64, Vec<Event>)>>,
        journal: Arc<Journal>,
        tx: mpsc::Sender<Event>,
        rx: Mutex<Option<mpsc::Receiver<Event>>>,
    }

    impl ScriptedSession {
        fn new(script: Vec<Vec<Event>>) -> (Self, Arc<Journal>) {
            Self::timed(script.into_iter().map(|w| (0, w)).collect())
        }

        /// `(delay_ms, wave)` — a wave lands after the delay, letting
        /// tests order provider events against input events.
        fn timed(script: Vec<(u64, Vec<Event>)>) -> (Self, Arc<Journal>) {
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
        async fn prompt(&self, p: Prompt) -> Result<()> {
            let summaries = p
                .results
                .unwrap_or_default()
                .into_iter()
                .map(|r| r.summary)
                .collect();
            self.journal
                .prompts
                .lock()
                .unwrap()
                .push((p.text.clone(), summaries));
            // Pop under the guard, drop it, then send — a guard held
            // across .await makes the future non-Send.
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
        async fn steer(&self, text: String) -> Result<()> {
            self.journal.steers.lock().unwrap().push(text);
            Ok(())
        }
        async fn cancel(&self) -> Result<()> {
            *self.journal.cancelled.lock().unwrap() = true;
            Ok(())
        }
        fn take_events(&mut self) -> Option<mpsc::Receiver<Event>> {
            self.rx.lock().unwrap().take()
        }
    }

    /// What the UI surfaced — shared so the moved-in sink stays
    /// inspectable.
    #[derive(Default)]
    struct UiJournal {
        questions: Mutex<Vec<String>>,
        asks: Mutex<Vec<String>>,
        statuses: Mutex<Vec<SessionStatus>>,
    }

    struct ScriptedUi {
        answers: Mutex<VecDeque<bool>>,
        journal: Arc<UiJournal>,
    }

    impl ScriptedUi {
        fn approving() -> (Self, Arc<UiJournal>) {
            let j = Arc::new(UiJournal::default());
            (
                Self {
                    answers: Mutex::new(vec![true; 8].into()),
                    journal: j.clone(),
                },
                j,
            )
        }
        fn denying() -> (Self, Arc<UiJournal>) {
            let j = Arc::new(UiJournal::default());
            (
                Self {
                    answers: Mutex::new(vec![false].into()),
                    journal: j.clone(),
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
            self.answers.lock().unwrap().pop_front().unwrap_or(false)
        }
        async fn ask(&mut self, question: &str) -> String {
            self.journal.asks.lock().unwrap().push(question.to_string());
            "the answer".into()
        }
        fn chunk(&mut self, _text: &str) {}
        fn status(&mut self, status: SessionStatus) {
            self.journal.statuses.lock().unwrap().push(status);
        }
        fn warn(&mut self, _msg: &str) {}
    }

    const EVENTS_CAP: usize = 256;

    fn batch(actions: Vec<Action>) -> Event {
        Event::ActionBatch(ActionBatch {
            schema_version: SCHEMA_VERSION,
            actions,
        })
    }

    fn click(x: i32, y: i32, consequential: bool) -> Action {
        Action::LeftClick(PointerArgs {
            target: Target::Point {
                display_id: 0,
                x,
                y,
            },
            consequential,
        })
    }

    /// Result summaries carried by prompts that had `results`.
    fn result_summaries(j: &Journal) -> Vec<String> {
        j.prompts
            .lock()
            .unwrap()
            .iter()
            .flat_map(|(_, r)| r.clone())
            .collect()
    }

    #[tokio::test]
    async fn full_cycle_batch_executes_then_done() {
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (sess, j) = ScriptedSession::new(vec![vec![
            batch(vec![click(10, 10, false)]),
            batch(vec![Action::Done {
                summary: "task complete".into(),
            }]),
        ]]);
        let (ui, _) = ScriptedUi::approving();
        let mut lo =
            SessionLoop::new(fake.clone(), overlay, Box::new(sess), None, ui, false).unwrap();
        let status = lo.run("do it").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        let journal = fake.journal();
        assert_eq!(journal.len(), 1);
        assert!(matches!(journal[0], Action::LeftClick(_)));
        // The executed batch's result went back to the provider.
        assert!(
            result_summaries(&j).iter().any(|s| s.contains("#0: ok")),
            "expected a results prompt carrying the click result"
        );
    }

    #[tokio::test]
    async fn consequential_review_approve_resubmits() {
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (sess, j) = ScriptedSession::new(vec![vec![
            batch(vec![click(5, 5, true)]),
            batch(vec![Action::Done {
                summary: "done".into(),
            }]),
        ]]);
        let (ui, uj) = ScriptedUi::approving();
        let mut lo =
            SessionLoop::new(fake.clone(), overlay, Box::new(sess), None, ui, false).unwrap();
        let status = lo.run("click it").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        assert_eq!(uj.questions.lock().unwrap().len(), 1, "one review asked");
        assert_eq!(fake.journal().len(), 1, "approved click executed");
        assert!(result_summaries(&j).iter().any(|s| s.contains("ok")));
    }

    /// Two consequential actions in one batch: the second re-enters
    /// `run_batch` as pending_tail and is allowed by the first
    /// approval's class grant (not silently executed).
    #[tokio::test]
    async fn pending_tail_revets_through_run_batch() {
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (sess, j) = ScriptedSession::new(vec![vec![
            batch(vec![
                click(5, 5, true),
                Action::Type(TypeArgs {
                    text: "hi".into(),
                    consequential: true,
                }),
            ]),
            batch(vec![Action::Done {
                summary: "done".into(),
            }]),
        ]]);
        let (ui, uj) = ScriptedUi::approving();
        let mut lo =
            SessionLoop::new(fake.clone(), overlay, Box::new(sess), None, ui, false).unwrap();
        let status = lo.run("two").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        // Click and Type are different ActionClasses — the tail
        // re-vets through run_batch and prompts its own review.
        assert_eq!(uj.questions.lock().unwrap().len(), 2);
        assert_eq!(fake.journal().len(), 2, "both actions executed");
        assert!(!result_summaries(&j).is_empty());
    }

    #[tokio::test]
    async fn denied_review_drops_batch() {
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (sess, j) = ScriptedSession::new(vec![vec![
            batch(vec![click(5, 5, true), click(9, 9, true)]),
            Event::Done {
                summary: "ended".into(),
            },
        ]]);
        let (ui, _) = ScriptedUi::denying();
        let mut lo =
            SessionLoop::new(fake.clone(), overlay, Box::new(sess), None, ui, false).unwrap();
        let status = lo.run("risky").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        // Nothing reached the substrate.
        assert!(fake.journal().is_empty());
        // …and the provider was told — the denial rides the tool result.
        let summaries = result_summaries(&j);
        assert!(
            summaries.iter().any(|s| s.contains("denied by user")),
            "provider must see the denial, got {summaries:?}"
        );
        assert!(
            summaries.iter().any(|s| s.contains("dropped")),
            "dropped pending tail must be reported, got {summaries:?}"
        );
    }

    #[tokio::test]
    async fn ask_user_answer_rides_the_tool_result() {
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (sess, j) = ScriptedSession::new(vec![vec![
            batch(vec![Action::AskUser {
                question: "which?".into(),
            }]),
            Event::Done {
                summary: "done".into(),
            },
        ]]);
        let (ui, uj) = ScriptedUi::approving();
        let mut lo = SessionLoop::new(fake, overlay, Box::new(sess), None, ui, false).unwrap();
        let status = lo.run("ask").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        assert_eq!(uj.asks.lock().unwrap().as_slice(), ["which?"]);
        assert!(
            result_summaries(&j)
                .iter()
                .any(|s| s.contains("user answered \"the answer\"")),
            "answer must ride the TurnResult, got {:?}",
            result_summaries(&j)
        );
    }

    #[tokio::test]
    async fn esc_twice_cancels_session() {
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (tx, rx) = mpsc::channel(16);
        let (sess, j) = ScriptedSession::new(vec![vec![Event::Chunk("thinking".into())]]);
        let (ui, _) = ScriptedUi::approving();
        let mut lo = SessionLoop::new(fake, overlay, Box::new(sess), Some(rx), ui, false).unwrap();
        tx.send(InputEvent::Chord(0)).await.unwrap(); // summon — ignored
        tx.send(InputEvent::Chord(1)).await.unwrap(); // Esc×2 — halt
        let status = lo.run("x").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        assert!(*j.cancelled.lock().unwrap(), "session must be cancelled");
    }

    #[tokio::test]
    async fn closed_input_channel_does_not_wedge() {
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (tx, rx) = mpsc::channel::<InputEvent>(16);
        drop(tx); // listener died — the leg must pend, not hot-loop
        let (sess, _) = ScriptedSession::new(vec![vec![Event::Done {
            summary: "d".into(),
        }]]);
        let (ui, _) = ScriptedUi::approving();
        let mut lo = SessionLoop::new(fake, overlay, Box::new(sess), Some(rx), ui, false).unwrap();
        let status = tokio::time::timeout(Duration::from_secs(5), lo.run("x"))
            .await
            .expect("closed channel must not wedge the loop")
            .unwrap();
        assert_eq!(status, SessionStatus::Done);
    }

    #[tokio::test]
    async fn takeover_activity_pauses_and_resumes() {
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (tx, rx) = mpsc::channel(16);
        // wave1 lands 80ms after the prompt; Activity (sent at t≈0)
        // is the only ready leg until then → pause is deterministic.
        let (sess, _) = ScriptedSession::timed(vec![
            (80, vec![batch(vec![click(1, 1, false)])]),
            (
                0,
                vec![Event::Done {
                    summary: "d".into(),
                }],
            ),
        ]);
        let (ui, uj) = ScriptedUi::approving();
        let mut lo =
            SessionLoop::new(fake.clone(), overlay, Box::new(sess), Some(rx), ui, false).unwrap();
        // Real user input → pause; the batch queues behind it, then
        // the quiet window drains it.
        tx.send(InputEvent::Activity).await.unwrap();
        let status = lo.run("x").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        let statuses = uj.statuses.lock().unwrap();
        assert!(
            statuses.contains(&SessionStatus::Paused),
            "pause must surface, got {statuses:?}"
        );
        let pause_at = statuses.iter().position(|s| *s == SessionStatus::Paused);
        let listen_after = statuses
            .iter()
            .rposition(|s| *s == SessionStatus::Listening);
        assert!(
            pause_at.is_some_and(|p| listen_after.is_some_and(|l| l > p)),
            "Listening must follow Paused, got {statuses:?}"
        );
        drop(statuses);
        // The held batch drained and executed after resume.
        assert_eq!(fake.journal().len(), 1);
    }
}
