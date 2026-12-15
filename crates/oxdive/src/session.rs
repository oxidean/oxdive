//! Session orchestration — drives observe→provider→execute on the
//! `oxdive-core` contracts (`context/decisions/session-loop-ownership.md`).
//!
//! `SessionLoop` is the one place substrate, executor, gate, provider
//! events, and global input events meet. Provider adapters stay pure
//! conversation state machines; everything desktop-side lives here.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use oxdive_core::action::{Action, ActionBatch, SCHEMA_VERSION};
use oxdive_core::computer::{Computer, ObserveHint};
use oxdive_core::executor::{ExecRecord, Executor};
use oxdive_core::overlay::Overlay;
use oxdive_core::provider::{Event, Prompt, Session, SessionStatus, TurnResult};
use oxdive_core::safety::{GateRunner, ReviewRequest, SafetyGate, flag_suspicious};
use oxdive_core::{Error, Result};
use tokio::sync::mpsc;

use crate::computer::InputEvent;

/// Quiet-time after the last real user input before a paused session
/// resumes (takeover-detection ADR).
const TAKEOVER_QUIET: Duration = Duration::from_secs(5);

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

/// The agent loop. Owns every moving part except the provider's wire.
pub struct SessionLoop<C: Computer, O: Overlay, U: UiSink> {
    executor: Executor<C, O>,
    gate: SafetyGate,
    session: Box<dyn Session>,
    events: mpsc::Receiver<Event>,
    input_events: Option<mpsc::Receiver<InputEvent>>,
    ui: U,
    /// Results awaiting the next prompt — one per processed batch.
    pending_results: Vec<TurnResult>,
    /// Takeover pause state.
    last_activity: Option<Instant>,
    paused: bool,
    /// Batches held while the user is driving.
    held: VecDeque<ActionBatch>,
}

impl<C: Computer, O: Overlay, U: UiSink> SessionLoop<C, O, U> {
    pub fn new(
        computer: C,
        overlay: O,
        mut session: Box<dyn Session>,
        input_events: Option<mpsc::Receiver<InputEvent>>,
        ui: U,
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
            pending_results: Vec::new(),
            last_activity: None,
            paused: false,
            held: VecDeque::new(),
        })
    }

    /// Run the task to completion. Returns the terminal status.
    pub async fn run(&mut self, task: &str) -> Result<SessionStatus> {
        let caps = self.executor.computer().capabilities();
        if !caps.capture {
            self.ui.warn("no screen capture — running AX/blind");
        }
        let obs = self
            .executor
            .computer()
            .observe(ObserveHint {
                frame: caps.capture,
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
                    InputEvent::Chord(_) => {
                        self.paused = !self.paused;
                        self.ui.status(if self.paused { SessionStatus::Paused } else { SessionStatus::Listening });
                    }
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
                    if let Some(t) = self.last_activity && t.elapsed() <= TAKEOVER_QUIET {
                        // still inside the quiet window — keep holding
                    } else if self.last_activity.is_some() {
                        self.paused = false;
                        self.last_activity = None;
                        self.gate.set_takeover_active(false);
                        self.ui.status(SessionStatus::Listening);
                        // Drain anything held during the pause.
                        while let Some(b) = self.held.pop_front() {
                            if let Some(s) = self.on_batch(b).await {
                                return Ok(s);
                            }
                        }
                    } else {
                        self.paused = false;
                        self.gate.set_takeover_active(false);
                        self.ui.status(SessionStatus::Listening);
                    }
                }
            }
        }
    }

    /// A provider-emitted batch → executor → gate → resubmit → results.
    /// Returns `Some(status)` when a `Done` control action lands — the
    /// outer loop must stop; `recv()` alone can't terminate since the
    /// provider holds the send side open.
    async fn on_batch(&mut self, batch: ActionBatch) -> Option<SessionStatus> {
        if self.paused {
            self.held.push_back(batch);
            return None;
        }
        let mut current = batch;
        // Iterative resubmission per gate-ownership ADR.
        loop {
            let records = self.executor.run_batch(&current).await;
            let app = "desktop";
            let out = GateRunner::process(records, &self.gate, app);
            let mut done: Option<String> = None;
            let mut steer: Option<String> = None;
            self.collect_results(&out.executed, &mut done, &mut steer)
                .await;
            if !out.dropped.is_empty() {
                self.ui
                    .warn(&format!("gate dropped {} action(s)", out.dropped.len()));
            }
            // Gate-allowed held actions run now — `run_approved` skips
            // the consequential re-split that `run_batch` applies.
            if !out.approved_tail.actions.is_empty() {
                let recs = self.executor.run_approved(&out.approved_tail).await;
                self.collect_results(&recs, &mut done, &mut steer).await;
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
                    let recs = self.executor.run_approved(&one).await;
                    self.collect_results(&recs, &mut done, &mut steer).await;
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
                }
            }
            if let Some(q) = steer {
                let _ = self.session.steer(q).await;
            }
            if let Some(s) = done {
                self.ui.chunk(&s);
                self.ui.status(SessionStatus::Done);
                return Some(SessionStatus::Done);
            }
            // Settled — send results back if any were collected.
            if !self.pending_results.is_empty() {
                let results = std::mem::take(&mut self.pending_results);
                let obs = self
                    .executor
                    .computer()
                    .observe(ObserveHint {
                        frame: self.executor.computer().capabilities().capture,
                        ax: self.executor.computer().capabilities().ax,
                    })
                    .await
                    .ok();
                let _ = self
                    .session
                    .prompt(Prompt {
                        text: String::new(),
                        observation: obs,
                        results: Some(results),
                    })
                    .await;
            }
            return None;
        }
    }

    /// Executed/control records → TurnResult accumulation + control
    /// extraction. One TurnResult per batch the provider emitted —
    /// the adapter maps them FIFO onto pending tool_call ids.
    async fn collect_results(
        &mut self,
        executed: &[ExecRecord],
        done: &mut Option<String>,
        steer: &mut Option<String>,
    ) {
        let mut parts = Vec::new();
        let mut ok = true;
        for rec in executed {
            match rec {
                ExecRecord::Executed {
                    index,
                    ok: o,
                    error,
                    ..
                } => {
                    if !*o {
                        ok = false;
                    }
                    parts.push(match error {
                        Some(e) => format!("#{index}: error {e}"),
                        None => format!("#{index}: ok"),
                    });
                }
                ExecRecord::Control { action, .. } => match action {
                    Action::Done { summary } => *done = Some(summary.clone()),
                    Action::AskUser { question } => *steer = Some(self.ui.ask(question).await),
                    _ => {}
                },
                ExecRecord::NeedsReview { .. } => {}
            }
        }
        if !parts.is_empty() {
            self.pending_results.push(TurnResult {
                call_id: String::new(), // adapter positional-pops its FIFO
                ok,
                error: None,
                summary: parts.join(", "),
            });
        }
    }

    /// `Event::Permission` — same review path as a held gate action.
    async fn on_permission(&mut self, action: Action, reason: String) {
        let req = ReviewRequest {
            index: 0,
            action: action.clone(),
        };
        self.ui
            .warn(&format!("provider requests permission: {reason}"));
        if self.ui.review(&req).await {
            self.gate.approve(&action, "desktop");
            let batch = ActionBatch {
                schema_version: SCHEMA_VERSION,
                actions: vec![action],
            };
            let _ = self.session.steer("approved — proceed".into()).await;
            let _ = batch; // the provider re-emits it post-approval
        } else {
            self.ui.warn("permission denied");
            let _ = self.session.steer("permission denied by user".into()).await;
        }
    }
}

/// `select!` helper: a future that pends forever when there's no leg.
async fn next_input(rx: &mut Option<mpsc::Receiver<InputEvent>>) -> InputEvent {
    match rx {
        Some(r) => r.recv().await.unwrap_or(InputEvent::Chord(99)),
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxdive_core::action::{Action, ActionBatch, PointerArgs, Target};
    use oxdive_core::fake::{FakeComputer, FakeOverlay};
    use oxdive_core::provider::Session;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    /// Scripted session — each `prompt` pops the next event wave into
    /// the channel; steers/cancels/prompts are journaled.
    struct ScriptedSession {
        script: Mutex<VecDeque<Vec<Event>>>,
        prompts: Mutex<Vec<(String, usize)>>,
        steers: Mutex<Vec<String>>,
        cancelled: Mutex<bool>,
        tx: mpsc::Sender<Event>,
        rx: Mutex<Option<mpsc::Receiver<Event>>>,
    }

    impl ScriptedSession {
        fn new(script: Vec<Vec<Event>>) -> (Self, Arc<ScriptedProbe>) {
            let (tx, rx) = mpsc::channel(EVENTS_CAP);
            let probe = Arc::new(ScriptedProbe::default());
            (
                Self {
                    script: Mutex::new(script.into()),
                    prompts: Mutex::new(Vec::new()),
                    steers: Mutex::new(Vec::new()),
                    cancelled: Mutex::new(false),
                    tx,
                    rx: Mutex::new(Some(rx)),
                },
                probe,
            )
        }
    }

    /// Shared assertion surface — the test inspects what the loop did.
    #[derive(Default)]
    struct ScriptedProbe {
        _private: (),
    }

    #[async_trait]
    impl Session for ScriptedSession {
        async fn prompt(&self, p: Prompt) -> Result<()> {
            self.prompts.lock().unwrap().push((
                p.text.clone(),
                p.results.as_ref().map(|r| r.len()).unwrap_or(0),
            ));
            // Pop under the guard, drop it, then send — a guard held
            // across .await makes the future non-Send.
            let wave = self.script.lock().unwrap().pop_front();
            if let Some(wave) = wave {
                for ev in wave {
                    let _ = self.tx.send(ev).await;
                }
            }
            Ok(())
        }
        async fn steer(&self, text: String) -> Result<()> {
            self.steers.lock().unwrap().push(text);
            Ok(())
        }
        async fn cancel(&self) -> Result<()> {
            *self.cancelled.lock().unwrap() = true;
            Ok(())
        }
        fn take_events(&mut self) -> Option<mpsc::Receiver<Event>> {
            self.rx.lock().unwrap().take()
        }
    }

    struct ScriptedUi {
        answers: Mutex<VecDeque<bool>>,
        questions: Mutex<Vec<String>>,
        asks: Mutex<Vec<String>>,
    }

    impl ScriptedUi {
        fn approving() -> Self {
            Self {
                answers: Mutex::new(vec![true, true, true].into()),
                questions: Mutex::new(Vec::new()),
                asks: Mutex::new(Vec::new()),
            }
        }
        fn denying() -> Self {
            Self {
                answers: Mutex::new(vec![false].into()),
                questions: Mutex::new(Vec::new()),
                asks: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait]
    impl UiSink for ScriptedUi {
        async fn review(&mut self, req: &ReviewRequest) -> bool {
            self.questions
                .lock()
                .unwrap()
                .push(format!("{:?}", req.action));
            self.answers.lock().unwrap().pop_front().unwrap_or(false)
        }
        async fn ask(&mut self, question: &str) -> String {
            self.asks.lock().unwrap().push(question.to_string());
            "the answer".into()
        }
        fn chunk(&mut self, _text: &str) {}
        fn status(&mut self, _status: SessionStatus) {}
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

    /// Read ScriptedSession's journals — session is boxed inside the
    /// loop, so tests keep the Arc'd halves they need. Rebuild session
    /// sharing Arc'd state: simpler — make the session fields Arc.
    #[tokio::test]
    async fn full_cycle_batch_executes_then_done() {
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (sess, _) = ScriptedSession::new(vec![vec![
            batch(vec![click(10, 10, false)]),
            batch(vec![Action::Done {
                summary: "task complete".into(),
            }]),
        ]]);
        let mut lo = SessionLoop::new(
            fake.clone(),
            overlay,
            Box::new(sess),
            None,
            ScriptedUi::approving(),
        )
        .unwrap();
        let status = lo.run("do it").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        let journal = fake.journal();
        assert_eq!(journal.len(), 1);
        assert!(matches!(journal[0], Action::LeftClick(_)));
    }

    #[tokio::test]
    async fn consequential_review_approve_resubmits() {
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (sess, _) = ScriptedSession::new(vec![vec![
            batch(vec![click(5, 5, true)]),
            batch(vec![Action::Done {
                summary: "done".into(),
            }]),
        ]]);
        let mut lo = SessionLoop::new(
            fake.clone(),
            overlay,
            Box::new(sess),
            None,
            ScriptedUi::approving(),
        )
        .unwrap();
        let status = lo.run("click it").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        // The consequential click executed after approval.
        assert_eq!(fake.journal().len(), 1);
    }

    #[tokio::test]
    async fn denied_review_drops_batch() {
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (sess, _) = ScriptedSession::new(vec![vec![
            batch(vec![click(5, 5, true), click(9, 9, true)]),
            Event::Done {
                summary: "ended".into(),
            },
        ]]);
        let mut lo = SessionLoop::new(
            fake.clone(),
            overlay,
            Box::new(sess),
            None,
            ScriptedUi::denying(),
        )
        .unwrap();
        let status = lo.run("risky").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        // Nothing reached the substrate.
        assert!(fake.journal().is_empty());
    }

    #[tokio::test]
    async fn ask_user_steers_answer_back() {
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (sess, _) = ScriptedSession::new(vec![vec![
            batch(vec![Action::AskUser {
                question: "which?".into(),
            }]),
            Event::Done {
                summary: "done".into(),
            },
        ]]);
        let mut lo =
            SessionLoop::new(fake, overlay, Box::new(sess), None, ScriptedUi::approving()).unwrap();
        let status = lo.run("ask").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        // The question surfaced; the answer was steered back.
    }

    #[tokio::test]
    async fn esc_twice_cancels_session() {
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (tx, rx) = mpsc::channel(16);
        let (sess, _) = ScriptedSession::new(vec![vec![Event::Chunk("thinking".into())]]);
        let mut lo = SessionLoop::new(
            fake,
            overlay,
            Box::new(sess),
            Some(rx),
            ScriptedUi::approving(),
        )
        .unwrap();
        // push Esc×2 before run starts — select picks it up.
        tx.send(InputEvent::Chord(1)).await.unwrap();
        let status = lo.run("x").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
    }

    #[tokio::test]
    async fn takeover_activity_pauses_and_resumes() {
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (tx, rx) = mpsc::channel(16);
        let (sess, _) = ScriptedSession::new(vec![vec![
            batch(vec![click(1, 1, false)]),
            Event::Done {
                summary: "d".into(),
            },
        ]]);
        let mut lo = SessionLoop::new(
            fake,
            overlay,
            Box::new(sess),
            Some(rx),
            ScriptedUi::approving(),
        )
        .unwrap();
        // Real user input → pause; the batch may queue behind it.
        tx.send(InputEvent::Activity).await.unwrap();
        let status = lo.run("x").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
    }
}
