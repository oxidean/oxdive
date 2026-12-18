//! Session orchestration — drives observe→provider→execute on the
//! `oxkite-core` contracts (`context/decisions/session-loop-ownership.md`).
//!
//! `SessionLoop` is the one place substrate, executor, gate, provider
//! events, and global input events meet. Provider adapters stay pure
//! conversation state machines; everything desktop-side lives here.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use oxkite_core::action::{Action, ActionBatch, SCHEMA_VERSION, Target};
use oxkite_core::computer::{Computer, Observation, ObserveHint};
use oxkite_core::executor::{ExecRecord, Executor};
use oxkite_core::overlay::Overlay;
use oxkite_core::provider::{Event, Prompt, Session, SessionStatus, TurnResult};
use oxkite_core::safety::{GateRunner, ReviewRequest, SafetyGate, flag_suspicious};
use oxkite_core::{Error, Result, SessionMode};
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

/// Guide-mode batch disposition (`guide-actuation-disposition` ADR).
/// Produced once at batch entry — the resubmission loop then operates
/// purely in dispatched space (suppressed actions never enter, rewrites
/// are non-consequential so they can't reach review/tails).
struct GuidePlan {
    /// `dispatch` position → original provider-batch position (the
    /// numbering the provider sees in result lines).
    orig_index: Vec<usize>,
    /// `(original position, target)` — actuation actions shown on screen
    /// via direct overlay emphasis instead of executed.
    shown: Vec<(usize, Target)>,
    /// Original positions dropped outright (untargeted actuation).
    suppressed: Vec<usize>,
}

/// Partition a provider batch for Guide mode: targeted actuation leaves
/// the batch for direct overlay emphasis + a not-executed row,
/// untargeted actuation drops to a not-executed row, non-actuation
/// passes through. Rewrites never enter the executor path, so
/// resubmission tails can't relabel or re-execute them (WI-7 review
/// finding H1). A provider-emitted `PointerEmphasis` is forced
/// non-consequential — a review prompt for an overlay pulse is noise.
/// Returns `None` when the batch contains no actuation.
fn guide_partition(batch: &ActionBatch) -> Option<(ActionBatch, GuidePlan)> {
    if !batch.actions.iter().any(Action::is_actuation) {
        return None;
    }
    let mut dispatch = Vec::with_capacity(batch.actions.len());
    let mut plan = GuidePlan {
        orig_index: Vec::with_capacity(batch.actions.len()),
        shown: Vec::new(),
        suppressed: Vec::new(),
    };
    for (i, a) in batch.actions.iter().enumerate() {
        if a.is_actuation() {
            match a.target() {
                Some(t) => plan.shown.push((i, t.clone())),
                None => plan.suppressed.push(i),
            }
            continue;
        }
        plan.orig_index.push(i);
        dispatch.push(match a {
            Action::PointerEmphasis(p) => {
                Action::PointerEmphasis(oxkite_core::action::PointerArgs {
                    target: p.target.clone(),
                    consequential: false,
                })
            }
            _ => a.clone(),
        });
    }
    Some((
        ActionBatch {
            schema_version: batch.schema_version,
            actions: dispatch,
        },
        plan,
    ))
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
        // spawn_blocking — the future must stay poll-preemptible so the
        // halt chord's select can abandon it (`halt-during-review` ADR).
        // An abandoned read leaks one thread parked on stdin's lock;
        // bounded-one-per-process because halt ends the session.
        let line = tokio::task::spawn_blocking(|| {
            let mut line = String::new();
            std::io::stdin().read_line(&mut line).ok().map(|_| line)
        })
        .await
        .ok()
        .flatten();
        match line {
            Some(l) => matches!(l.trim(), "y" | "Y" | "yes" | "YES"),
            None => false,
        }
    }

    async fn ask(&mut self, question: &str) -> String {
        eprintln!("[agent asks] {question}");
        tokio::task::spawn_blocking(|| {
            let mut line = String::new();
            let _ = std::io::stdin().read_line(&mut line);
            line.trim().to_string()
        })
        .await
        .unwrap_or_default()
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

/// Session input channels (mid-run-steering ADR): substrate events
/// (chords/activity) plus UI text (steers/answers) — typed separately
/// so the substrate enum stays honest.
#[derive(Default)]
pub struct SessionInput {
    /// Substrate input-events proxy — chords, activity.
    pub events: Option<mpsc::Receiver<InputEvent>>,
    /// Steer/answer text from the UI — bar prompt submits land here.
    pub texts: Option<mpsc::Receiver<String>>,
}

impl SessionInput {
    /// No input channels — the common headless/test case.
    pub fn none() -> Self {
        Self::default()
    }
}

/// The agent loop. Owns every moving part except the provider's wire.
pub struct SessionLoop<C: Computer, O: Overlay, U: UiSink> {
    executor: Executor<C, O>,
    gate: SafetyGate,
    session: Box<dyn Session>,
    events: mpsc::Receiver<Event>,
    input_events: Option<mpsc::Receiver<InputEvent>>,
    /// InputEvents consumed by review-site selects that aren't the
    /// halt chord — replayed at the next main-select iteration
    /// (`halt-during-review` ADR). Review-site polling reads the
    /// channel only — reading the stash would re-consume what it
    /// just stashed (livelock).
    event_stash: VecDeque<InputEvent>,
    /// Set when the chord fired inside a parked review/ask — the run
    /// loop turns it into the shared halt body.
    halt_requested: bool,
    texts: Option<mpsc::Receiver<String>>,
    ui: U,
    /// Whether the provider wants frames in observations (--vision).
    vision: bool,
    /// Guide vs Do — immutable for the session (WI-10 owns flips).
    mode: SessionMode,
    /// Results awaiting the next prompt — one per processed batch.
    pending_results: Vec<TurnResult>,
    /// Takeover pause state.
    last_activity: Option<Instant>,
    paused: bool,
    /// Batches/asks held while the user is driving.
    held: VecDeque<HeldItem>,
    /// Last observe() warning set — dedupes dead-leg repeats; only
    /// set-changes surface (WI-0018).
    last_warnings: Vec<String>,
}

impl<C: Computer, O: Overlay, U: UiSink> SessionLoop<C, O, U> {
    pub fn new(
        computer: C,
        overlay: O,
        mut session: Box<dyn Session>,
        input: SessionInput,
        ui: U,
        vision: bool,
        mode: SessionMode,
    ) -> Result<Self> {
        let caps = computer.capabilities();
        // Guide never actuates, so an absent input leg isn't a defect
        // there (`guide-null-input` ADR); Do still requires it.
        if mode == SessionMode::Do && !caps.input_pointer && !caps.input_keyboard {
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
            input_events: input.events,
            event_stash: VecDeque::new(),
            halt_requested: false,
            texts: input.texts,
            ui,
            vision,
            mode,
            pending_results: Vec::new(),
            last_activity: None,
            paused: false,
            held: VecDeque::new(),
            last_warnings: Vec::new(),
        })
    }

    /// observe() with degrade surfacing (WI-0018): per-channel warnings
    /// ride the Observation — warn on set-change only (dead legs warn
    /// once, recovery signals). A hard Err warns instead of going
    /// silent (replaces bare .ok()).
    async fn observe(&mut self) -> Option<Observation> {
        let caps = self.executor.computer().capabilities();
        match self
            .executor
            .computer()
            .observe(ObserveHint {
                frame: self.vision && caps.capture,
                ax: caps.ax,
            })
            .await
        {
            Ok(obs) => {
                for w in &obs.warnings {
                    if !self.last_warnings.contains(w) {
                        self.ui.warn(w);
                    }
                }
                for old in &self.last_warnings {
                    if !obs.warnings.contains(old) {
                        self.ui.chunk(&format!("{old} — recovered"));
                    }
                }
                self.last_warnings = obs.warnings.clone();
                Some(obs)
            }
            Err(e) => {
                self.ui.warn(&format!("observe failed: {e}"));
                None
            }
        }
    }

    /// Run the task to completion. Returns the terminal status.
    pub async fn run(&mut self, task: &str) -> Result<SessionStatus> {
        // A fresh instruction starts a fresh decision cycle.
        self.gate.clear_denied();
        let caps = self.executor.computer().capabilities();
        if !caps.capture {
            self.ui.warn("no screen capture — running AX/blind");
        }
        if self.mode == SessionMode::Guide {
            self.ui
                .chunk("guide mode — describing only (actuation disabled)");
        }
        let obs = self.observe().await;
        if let Err(e) = self
            .session
            .prompt(Prompt {
                text: task.into(),
                observation: obs,
                results: None,
            })
            .await
        {
            self.ui.warn(&format!("prompt failed: {e}"));
            self.ui.status(SessionStatus::Failed);
            return Err(e);
        }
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
                        if self.halt_requested {
                            return Ok(SessionStatus::Done);
                        }
                    }
                    Some(Event::Status(s)) => self.ui.status(s),
                    Some(Event::Done { summary }) => {
                        self.flush_terminal(TurnAcc::default());
                        self.ui.chunk(&summary);
                        self.ui.status(SessionStatus::Done);
                        return Ok(SessionStatus::Done);
                    }
                    Some(Event::Error(e)) => {
                        self.ui.warn(&e);
                        self.ui.status(SessionStatus::Failed);
                        return Ok(SessionStatus::Failed);
                    }
                    None => {
                        // Provider channel closed without a terminal
                        // event — still surface Done so the journal
                        // gets a footer and the bar sees it end.
                        self.ui.status(SessionStatus::Done);
                        return Ok(SessionStatus::Done);
                    }
                },
                ie = next_input_or_stash(&mut self.input_events, &mut self.event_stash) => match ie {
                    InputEvent::Chord(1) => {
                        self.halt().await;
                        return Ok(SessionStatus::Done);
                    }
                    // Other chords (summon = 0) and hold releases
                    // (mic = 2) belong to the bar (WI-4, WI-0026);
                    // pause is Activity-driven only.
                    InputEvent::Chord(_) | InputEvent::ChordRelease(_) => {}
                    InputEvent::Activity => {
                        self.last_activity = Some(Instant::now());
                        if !self.paused {
                            self.paused = true;
                            self.gate.set_takeover_active(true);
                            self.ui.status(SessionStatus::Paused);
                        }
                    }
                },
                t = next_text(&mut self.texts) => {
                    // Steer is always live — held/paused/acting alike.
                    // The gate gates actions, never provider context.
                    self.ui.chunk(&format!("> {t}"));
                    if let Err(e) = self.session.steer(t).await {
                        self.ui.warn(&format!("steer failed: {e}"));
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
                                    if self.halt_requested {
                                        return Ok(SessionStatus::Done);
                                    }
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
        // Guide mode: partition once at entry — actuation becomes
        // emphasis (targeted) or a dropped not-executed row (untargeted).
        let (mut current, mut guide_plan) = match self.mode {
            SessionMode::Guide => match guide_partition(&batch) {
                Some((b, p)) => (b, Some(p)),
                None => (batch, None),
            },
            SessionMode::Do => (batch, None),
        };
        let mut acc = TurnAcc::new();
        let mut done: Option<String> = None;
        // Iterative resubmission per gate-ownership ADR.
        loop {
            if self.mode == SessionMode::Do {
                let _ = self
                    .executor
                    .overlay()
                    .set_actuating(first_target(&current).as_ref())
                    .await;
            }
            let records = self.executor.run_batch(&current).await;
            if self.mode == SessionMode::Do {
                let _ = self.executor.overlay().set_actuating(None).await;
            }
            // Focus-at-decision-time identity (`focused-app-contract`
            // ADR); `None` decides against the documented `*` unknown
            // sentinel and records no durable grant on approve. Only
            // queried when held actions exist — the focus query costs
            // real IPC, and clean batches never consult it.
            let app = if records
                .iter()
                .any(|r| matches!(r, ExecRecord::NeedsReview { .. }))
            {
                self.executor.computer().focused_app().await
            } else {
                None
            };
            let app_key = app.as_deref().unwrap_or("*");
            let out = GateRunner::process(records, &self.gate, app_key);
            self.accumulate(&out.executed, &mut acc, &mut done, guide_plan.as_ref())
                .await;
            if self.halt_requested {
                self.halt().await;
                return Some(SessionStatus::Done);
            }
            if let Some(plan) = guide_plan.take() {
                // Direct emphasis for targeted actuation — bypasses the
                // executor, so resubmission tails can't relabel it.
                for (i, t) in &plan.shown {
                    acc.ok = false;
                    acc.parts.push(match self.executor.overlay().emphasize(t).await {
                        Ok(()) => match t {
                            Target::Point { .. } => {
                                format!("#{i}: guide mode — shown on screen, not performed")
                            }
                            Target::Ax(_) => format!(
                                "#{i}: guide mode — not performed (pointed at target when resolvable)"
                            ),
                        },
                        Err(e) => format!(
                            "#{i}: guide mode — actuation not performed (target emphasis failed: {e})"
                        ),
                    });
                }
                // Suppressed actions produce only the not-executed row —
                // nothing was dispatched for them.
                for i in &plan.suppressed {
                    acc.ok = false;
                    acc.parts.push(format!(
                        "#{i}: guide mode — actuation disabled, not performed"
                    ));
                }
            }
            for a in &out.dropped {
                self.ui.warn("gate dropped a held action");
                acc.parts
                    .push(format!("dropped (gate denied/halted): {a:?}"));
                acc.ok = false;
            }
            // Gate-allowed held actions run now — `run_approved` skips
            // the consequential re-split that `run_batch` applies.
            if !out.approved_tail.actions.is_empty() {
                if self.mode == SessionMode::Do {
                    let _ = self
                        .executor
                        .overlay()
                        .set_actuating(first_target(&out.approved_tail).as_ref())
                        .await;
                }
                let recs = self.executor.run_approved(&out.approved_tail).await;
                if self.mode == SessionMode::Do {
                    let _ = self.executor.overlay().set_actuating(None).await;
                }
                self.accumulate(&recs, &mut acc, &mut done, None).await;
                if self.halt_requested {
                    self.halt().await;
                    return Some(SessionStatus::Done);
                }
            }
            if let Some(req) = out.review.first() {
                // Review boundary — decide; on approve, run the vetted
                // action then continue the loop on `pending_tail` (still
                // unvetted → normal `run_batch` vetting).
                if let Some(app) = &app {
                    self.ui.warn(&format!("focused application: {app}"));
                } else {
                    self.ui.warn("focused application: unknown");
                }
                let approved = match self.review_or_halt(req).await {
                    Ok(a) => a,
                    Err(ReviewHalt) => {
                        self.halt().await;
                        return Some(SessionStatus::Done);
                    }
                };
                if approved {
                    // `focused-app-degrade` ADR: a real identity mints a
                    // session grant; unknown identity approves this one
                    // action only (run_approved), the next consequential
                    // action re-prompts.
                    if let Some(app) = &app {
                        self.gate.approve(&req.action, app);
                    }
                    let one = ActionBatch {
                        schema_version: SCHEMA_VERSION,
                        actions: vec![req.action.clone()],
                    };
                    if self.mode == SessionMode::Do {
                        let _ = self
                            .executor
                            .overlay()
                            .set_actuating(first_target(&one).as_ref())
                            .await;
                    }
                    let recs = self.executor.run_approved(&one).await;
                    if self.mode == SessionMode::Do {
                        let _ = self.executor.overlay().set_actuating(None).await;
                    }
                    self.accumulate(&recs, &mut acc, &mut done, None).await;
                    if self.halt_requested {
                        self.halt().await;
                        return Some(SessionStatus::Done);
                    }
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
                self.flush_terminal(acc);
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
                let obs = self.observe().await;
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

    /// Terminal result visibility (`terminal-result-visibility` ADR):
    /// fold the batch's acc into `pending_results`, drain them to the
    /// user via `ui.chunk` — rows + perception-payload count notes —
    /// before the caller prints the done summary + status. No
    /// provider prompt post-Done (no next turn exists to consume it).
    fn flush_terminal(&mut self, acc: TurnAcc) {
        if !acc.parts.is_empty() {
            self.pending_results.push(acc.into_result());
        }
        for r in self.pending_results.drain(..) {
            self.ui.chunk(&r.summary);
            if !r.data.is_empty() {
                self.ui
                    .chunk(&format!("{} perception result(s) returned", r.data.len()));
            }
        }
    }

    /// Shared halt body (`halt-during-review` ADR) — warn, cancel the
    /// provider session, mark the gate terminal, surface Done.
    async fn halt(&mut self) {
        self.ui.warn("stop chord — halting");
        let _ = self.session.cancel().await;
        self.gate.halt();
        self.ui.status(SessionStatus::Done);
    }

    /// `ui.review` racing the input channel: `Chord(1)` abandons the
    /// (preemptible) review future; other InputEvents stash for the
    /// main select. `Err(ReviewHalt)` = halted mid-review.
    async fn review_or_halt(
        &mut self,
        req: &ReviewRequest,
    ) -> std::result::Result<bool, ReviewHalt> {
        let Self {
            ui,
            input_events,
            event_stash,
            ..
        } = self;
        // The review future is hoisted — recreating it per loop would
        // drop a parked card/leak a stdin read on every stashed event.
        let mut review = std::pin::pin!(ui.review(req));
        loop {
            tokio::select! {
                biased;
                ie = next_input(input_events) => match ie {
                    InputEvent::Chord(1) => return Err(ReviewHalt),
                    other => event_stash.push_back(other),
                },
                r = &mut review => return Ok(r),
            }
        }
    }

    /// `ask` analogue of `review_or_halt` — same preemption shape.
    async fn ask_or_halt(&mut self, question: &str) -> std::result::Result<String, ReviewHalt> {
        let Self {
            ui,
            input_events,
            event_stash,
            ..
        } = self;
        let mut ask = std::pin::pin!(ui.ask(question));
        loop {
            tokio::select! {
                biased;
                ie = next_input(input_events) => match ie {
                    InputEvent::Chord(1) => return Err(ReviewHalt),
                    other => event_stash.push_back(other),
                },
                r = &mut ask => return Ok(r),
            }
        }
    }

    /// Executed/control records → TurnResult accumulation + control
    /// extraction. Callers push ONE TurnResult per provider batch.
    /// `plan` (Guide mode, first dispatch only) maps record indices back
    /// to the provider's original positions and replaces rewritten
    /// actions' rows with the not-executed guide line.
    async fn accumulate(
        &mut self,
        executed: &[ExecRecord],
        acc: &mut TurnAcc,
        done: &mut Option<String>,
        plan: Option<&GuidePlan>,
    ) {
        let label = |index: usize| {
            plan.and_then(|p| p.orig_index.get(index).copied())
                .unwrap_or(index)
        };
        for rec in executed {
            match rec {
                ExecRecord::Executed {
                    index,
                    ok: o,
                    error,
                    data,
                    ..
                } => {
                    let orig = label(*index);
                    if !*o {
                        acc.ok = false;
                    }
                    acc.parts.push(match error {
                        Some(e) => format!("#{orig}: error {e}"),
                        None => format!("#{orig}: ok"),
                    });
                    // WI-0019: perception payloads ride the result.
                    if let Some(d) = data {
                        acc.data.push(d.clone());
                    }
                }
                ExecRecord::Control { index, action } => match action {
                    Action::Done { summary } => *done = Some(summary.clone()),
                    Action::AskUser { question } => {
                        let answer = match self.ask_or_halt(question).await {
                            Ok(a) => a,
                            Err(ReviewHalt) => {
                                self.halt_requested = true;
                                return;
                            }
                        };
                        // The answer goes back inside this batch's tool
                        // result — the provider's one pending call stays
                        // answered by its own TurnResult.
                        acc.parts
                            .push(format!("#{}: user answered \"{answer}\"", label(*index)));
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
        let app = self.executor.computer().focused_app().await;
        if let Some(app) = &app {
            self.ui.warn(&format!("focused application: {app}"));
        } else {
            self.ui.warn("focused application: unknown");
        }
        let approved = match self.review_or_halt(&req).await {
            Ok(a) => a,
            Err(ReviewHalt) => {
                self.halt().await;
                self.halt_requested = true;
                return;
            }
        };
        if approved {
            if let Some(app) = &app {
                self.gate.approve(&action, app);
            }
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
/// `ok` starts true and is falsified per row — a `Default`-derived
/// `false` would report every clean batch as failed (WI-7 review H3).
#[derive(Default)]
struct TurnAcc {
    parts: Vec<String>,
    ok: bool,
    data: Vec<oxkite_core::computer::OutcomeData>,
}

impl TurnAcc {
    fn new() -> Self {
        Self {
            parts: Vec::new(),
            ok: true,
            data: Vec::new(),
        }
    }
}

impl TurnAcc {
    fn into_result(self) -> TurnResult {
        TurnResult {
            call_id: String::new(), // adapter positional-pops its FIFO
            ok: self.ok,
            error: None,
            summary: self.parts.join(", "),
            data: self.data,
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

/// Marker: the halt chord fired inside a parked review/ask —
/// distinguishes "halted" from "answered" at wrapped call sites.
struct ReviewHalt;

/// Stash-first input poll (`halt-during-review` ADR): events a
/// review-site select consumed but didn't act on replay here before
/// the channel is polled again — nothing is eaten mid-review.
async fn next_input_or_stash(
    rx: &mut Option<mpsc::Receiver<InputEvent>>,
    stash: &mut VecDeque<InputEvent>,
) -> InputEvent {
    match stash.pop_front() {
        Some(e) => e,
        None => next_input(rx).await,
    }
}

/// Same pending semantics as `next_input`, for the text channel.
async fn next_text(rx: &mut Option<mpsc::Receiver<String>>) -> String {
    match rx {
        Some(r) => match r.recv().await {
            Some(t) => t,
            None => std::future::pending().await,
        },
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxkite_core::action::{Action, PointerArgs, Target, TypeArgs};
    use oxkite_core::fake::{FakeComputer, FakeOverlay};
    use std::sync::Arc;

    use crate::testkit::{Journal, ScriptedSession, ScriptedUi, batch};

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
        let mut lo = SessionLoop::new(
            fake.clone(),
            overlay,
            Box::new(sess),
            SessionInput::default(),
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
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
        let mut lo = SessionLoop::new(
            fake.clone(),
            overlay,
            Box::new(sess),
            SessionInput::default(),
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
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
        let mut lo = SessionLoop::new(
            fake.clone(),
            overlay,
            Box::new(sess),
            SessionInput::default(),
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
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
        let mut lo = SessionLoop::new(
            fake.clone(),
            overlay,
            Box::new(sess),
            SessionInput::default(),
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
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
        let mut lo = SessionLoop::new(
            fake,
            overlay,
            Box::new(sess),
            SessionInput::default(),
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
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
    async fn terminal_batch_results_reach_user_before_done() {
        // WI-0029: actuations + Done in ONE batch — the outcome rows
        // must surface to the user before the terminal status; today
        // acc is dropped silently at the `done` early return.
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (sess, _) = ScriptedSession::new(vec![vec![batch(vec![
            click(10, 10, false),
            Action::Done {
                summary: "task complete".into(),
            },
        ])]]);
        let (ui, uj) = ScriptedUi::approving();
        let mut lo = SessionLoop::new(
            fake,
            overlay,
            Box::new(sess),
            SessionInput::default(),
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
        let status = lo.run("do it").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        let chunks = uj.chunks.lock().unwrap().clone();
        let row_pos = chunks.iter().position(|c| c.contains("#0: ok"));
        let done_pos = chunks.iter().position(|c| c.contains("task complete"));
        assert!(row_pos.is_some(), "click outcome row dropped: {chunks:?}");
        assert!(done_pos.is_some());
        assert!(
            row_pos.unwrap() < done_pos.unwrap(),
            "rows must precede the done summary: {chunks:?}"
        );
    }

    #[tokio::test]
    async fn event_done_flushes_pending_results() {
        // AC2+AC4: pending TurnResults drain to the user on the
        // provider-level Done path, including a data count note.
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (sess, _) = ScriptedSession::new(vec![vec![Event::Done {
            summary: "task complete".into(),
        }]]);
        let (ui, uj) = ScriptedUi::approving();
        let mut lo = SessionLoop::new(
            fake,
            overlay,
            Box::new(sess),
            SessionInput::default(),
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
        // Seed an undelivered result + payload, then the Done arrives.
        lo.pending_results.push(TurnResult {
            call_id: "c1".into(),
            ok: true,
            error: None,
            summary: "#0: ok".into(),
            data: vec![oxkite_core::computer::OutcomeData::Text("t".into())],
        });
        let status = lo.run("x").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        let chunks = uj.chunks.lock().unwrap().clone();
        assert!(
            chunks.iter().any(|c| c.contains("#0: ok")),
            "pending result must flush: {chunks:?}"
        );
        assert!(
            chunks.iter().any(|c| c.contains("perception result")),
            "payload count note expected: {chunks:?}"
        );
        assert!(chunks.iter().any(|c| c.contains("task complete")));
    }

    #[tokio::test]
    async fn esc_twice_cancels_session() {
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (tx, rx) = mpsc::channel(16);
        let (sess, j) = ScriptedSession::new(vec![vec![Event::Chunk("thinking".into())]]);
        let (ui, _) = ScriptedUi::approving();
        let mut lo = SessionLoop::new(
            fake,
            overlay,
            Box::new(sess),
            SessionInput {
                events: Some(rx),
                ..Default::default()
            },
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
        tx.send(InputEvent::Chord(0)).await.unwrap(); // summon — ignored
        tx.send(InputEvent::Chord(1)).await.unwrap(); // Esc×2 — halt
        let status = lo.run("x").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        assert!(*j.cancelled.lock().unwrap(), "session must be cancelled");
    }

    #[tokio::test]
    async fn halt_chord_preempts_parked_review() {
        // WI-0024: Esc×2 during a parked review must halt — today the
        // review await sits outside the input select and the chord
        // would be eaten until the user answers.
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (tx, rx) = mpsc::channel(16);
        let (sess, j) = ScriptedSession::new(vec![
            vec![batch(vec![click(1, 1, true)])],
            vec![Event::Done {
                summary: "d".into(),
            }],
        ]);
        let (ui, _) = ScriptedUi::parking();
        let mut lo = SessionLoop::new(
            fake,
            overlay,
            Box::new(sess),
            SessionInput {
                events: Some(rx),
                ..Default::default()
            },
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
        // Chord lands before the review parks — it must not be eaten.
        tx.send(InputEvent::Chord(1)).await.unwrap();
        let status = tokio::time::timeout(Duration::from_secs(5), lo.run("x"))
            .await
            .expect("halt chord must preempt a parked review")
            .unwrap();
        assert_eq!(status, SessionStatus::Done);
        assert!(*j.cancelled.lock().unwrap(), "halt must cancel");
    }

    #[tokio::test]
    async fn review_select_stashes_non_halt_events() {
        // AC2: an Activity arriving mid-review is stashed (not eaten);
        // the racing Chord(1) still preempts. Exercises the helper
        // directly — deterministic without timing tricks.
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (tx, rx) = mpsc::channel(16);
        let (sess, _) = ScriptedSession::new(vec![vec![Event::Done {
            summary: "d".into(),
        }]]);
        let (ui, _) = ScriptedUi::parking();
        let mut lo = SessionLoop::new(
            fake,
            overlay,
            Box::new(sess),
            SessionInput {
                events: Some(rx),
                ..Default::default()
            },
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
        tx.send(InputEvent::Activity).await.unwrap();
        tx.send(InputEvent::Chord(1)).await.unwrap();
        let req = ReviewRequest {
            index: 0,
            action: click(1, 1, true),
        };
        let out = lo.review_or_halt(&req).await;
        assert!(matches!(out, Err(ReviewHalt)), "chord must preempt");
        assert!(
            matches!(lo.event_stash.front(), Some(InputEvent::Activity)),
            "activity must be stashed for replay, got {:?}",
            lo.event_stash
        );
        // And the stash pops before the channel — ordering preserved.
        assert!(matches!(
            next_input_or_stash(&mut lo.input_events, &mut lo.event_stash).await,
            InputEvent::Activity
        ));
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
        let mut lo = SessionLoop::new(
            fake,
            overlay,
            Box::new(sess),
            SessionInput {
                events: Some(rx),
                ..Default::default()
            },
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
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
        let mut lo = SessionLoop::new(
            fake.clone(),
            overlay,
            Box::new(sess),
            SessionInput {
                events: Some(rx),
                ..Default::default()
            },
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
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

    // ---- Event::Permission — provider-initiated review (ACP delegate path) ----

    /// A provider permission request carrying a consequential action —
    /// mirrors what `provider::acp::permission_events` surfaces, with a
    /// real actuation action so an approval mints a gate grant.
    fn permission_event() -> Event {
        Event::Permission {
            action: Box::new(click(50, 50, true)),
            reason: "agent requests permission: Run ls".into(),
        }
    }

    #[tokio::test]
    async fn permission_approve_steers_proceed_and_mints_grant() {
        // Approve → "approved — proceed" steer + gate grant for the
        // action's class+app; a later consequential same-class action
        // then runs without a second review.
        let fake = FakeComputer::new();
        fake.set_focused_app(Some("firefox"));
        let overlay = FakeOverlay::new();
        let (sess, j) = ScriptedSession::new(vec![vec![
            permission_event(),
            batch(vec![click(7, 7, true)]),
            Event::Done {
                summary: "d".into(),
            },
        ]]);
        let (ui, uj) = ScriptedUi::approving();
        let mut lo = SessionLoop::new(
            fake.clone(),
            overlay,
            Box::new(sess),
            SessionInput::none(),
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
        let status = lo.run("delegate a task").await.unwrap();
        assert_eq!(status, SessionStatus::Done);

        // Exactly one review — the permission request. The consequential
        // batch auto-allowed on the minted (Pointer, firefox) grant.
        let reviews = uj.reviews.lock().unwrap();
        assert_eq!(reviews.len(), 1, "grant should skip re-review");
        assert!(matches!(reviews[0].action, Action::LeftClick(_)));
        drop(reviews);
        let warns = uj.warns.lock().unwrap();
        assert!(
            warns
                .iter()
                .any(|w| w.contains("provider requests permission")),
            "permission warn missing: {warns:?}"
        );
        assert!(
            warns.iter().any(|w| w.contains("firefox")),
            "focused-app warn missing: {warns:?}"
        );
        drop(warns);
        assert!(
            j.steers
                .lock()
                .unwrap()
                .iter()
                .any(|s| s == "approved — proceed"),
            "approval must steer the provider: {:?}",
            j.steers.lock().unwrap()
        );
        // The batch click executed; the permission action itself is
        // re-emitted by the provider post-approval, not run here.
        assert_eq!(fake.journal().len(), 1);
    }

    #[tokio::test]
    async fn permission_deny_steers_denial() {
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (sess, j) = ScriptedSession::new(vec![vec![
            permission_event(),
            Event::Done {
                summary: "d".into(),
            },
        ]]);
        let (ui, uj) = ScriptedUi::denying();
        let mut lo = SessionLoop::new(
            fake,
            overlay,
            Box::new(sess),
            SessionInput::none(),
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
        let status = lo.run("delegate a task").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        assert_eq!(uj.reviews.lock().unwrap().len(), 1);
        assert!(
            uj.warns
                .lock()
                .unwrap()
                .iter()
                .any(|w| w == "permission denied"),
            "denial warn missing: {:?}",
            uj.warns.lock().unwrap()
        );
        assert!(
            j.steers
                .lock()
                .unwrap()
                .iter()
                .any(|s| s == "permission denied by user"),
            "denial must steer the provider: {:?}",
            j.steers.lock().unwrap()
        );
    }

    #[tokio::test]
    async fn permission_held_during_takeover_replays_after_resume() {
        // Activity pauses the loop; a Permission arriving while paused
        // must queue behind held batches and replay in order on resume.
        let fake = FakeComputer::new();
        fake.set_focused_app(Some("firefox"));
        let overlay = FakeOverlay::new();
        let (tx, rx) = mpsc::channel(16);
        // wave1 lands 50ms in — Activity (sent pre-run) pauses first;
        // the batch's results prompt pops wave2 = [Done] mid-drain.
        let (sess, j) = ScriptedSession::timed(vec![
            (
                50,
                vec![batch(vec![click(1, 1, false)]), permission_event()],
            ),
            (
                0,
                vec![Event::Done {
                    summary: "d".into(),
                }],
            ),
        ]);
        let (ui, uj) = ScriptedUi::approving();
        let mut lo = SessionLoop::new(
            fake.clone(),
            overlay,
            Box::new(sess),
            SessionInput {
                events: Some(rx),
                ..Default::default()
            },
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
        tx.send(InputEvent::Activity).await.unwrap();
        let status = lo.run("x").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        let statuses = uj.statuses.lock().unwrap();
        assert!(statuses.contains(&SessionStatus::Paused), "{statuses:?}");
        let pause_at = statuses.iter().position(|s| *s == SessionStatus::Paused);
        let listen_after = statuses
            .iter()
            .rposition(|s| *s == SessionStatus::Listening);
        assert!(
            pause_at.is_some_and(|p| listen_after.is_some_and(|l| l > p)),
            "resume must follow pause, got {statuses:?}"
        );
        drop(statuses);
        // Held items drained in order: batch executed, permission
        // reviewed + steered.
        assert_eq!(fake.journal().len(), 1);
        assert_eq!(uj.reviews.lock().unwrap().len(), 1);
        assert!(
            j.steers
                .lock()
                .unwrap()
                .iter()
                .any(|s| s == "approved — proceed"),
            "held permission must replay its review: {:?}",
            j.steers.lock().unwrap()
        );
    }

    #[tokio::test]
    async fn halt_chord_preempts_permission_review() {
        // Same preemption contract as gate reviews: Esc×2 while a
        // provider permission card is parked must halt the session.
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (tx, rx) = mpsc::channel(16);
        let (sess, j) = ScriptedSession::new(vec![vec![permission_event()]]);
        let (ui, _) = ScriptedUi::parking();
        let mut lo = SessionLoop::new(
            fake,
            overlay,
            Box::new(sess),
            SessionInput {
                events: Some(rx),
                ..Default::default()
            },
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
        tx.send(InputEvent::Chord(1)).await.unwrap();
        let status = tokio::time::timeout(Duration::from_secs(5), lo.run("x"))
            .await
            .expect("halt chord must preempt a parked permission review")
            .unwrap();
        assert_eq!(status, SessionStatus::Done);
        assert!(*j.cancelled.lock().unwrap(), "halt must cancel");
    }

    // ---- WI-0007 S2 — guide-mode filter ----

    fn guide_loop(
        script: Vec<Vec<Event>>,
    ) -> (
        SessionLoop<FakeComputer, FakeOverlay, ScriptedUi>,
        FakeComputer,
        FakeOverlay,
        Arc<Journal>,
    ) {
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (sess, j) = ScriptedSession::new(script);
        let (ui, _uj) = ScriptedUi::approving();
        let lo = SessionLoop::new(
            fake.clone(),
            overlay.clone(),
            Box::new(sess),
            SessionInput::default(),
            ui,
            false,
            SessionMode::Guide,
        )
        .unwrap();
        (lo, fake, overlay, j)
    }

    #[tokio::test]
    async fn guide_mode_never_actuates_and_reports_not_performed() {
        // Mixed batch: targeted click + untargeted key + real annotate.
        let (mut lo, fake, overlay, j) = guide_loop(vec![vec![
            batch(vec![
                click(10, 10, false),
                Action::Key(oxkite_core::action::KeyArgs {
                    key: "enter".into(),
                    modifiers: vec![],
                    consequential: false,
                }),
                Action::Annotate(oxkite_core::action::AnnotateArgs {
                    kind: oxkite_core::action::AnnotateKind::Circle,
                    target: Target::Point {
                        display_id: 0,
                        x: 1,
                        y: 2,
                    },
                    ttl_ms: None,
                    text: Some("here".into()),
                }),
            ]),
            batch(vec![Action::Done {
                summary: "guided".into(),
            }]),
        ]]);
        let status = lo.run("show me").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        // Zero actuation reached the computer.
        assert!(
            fake.journal().is_empty(),
            "guide mode must not actuate: {:?}",
            fake.journal()
        );
        // Overlay saw the direct emphasis + the model's annotate.
        let calls = overlay.calls();
        assert!(calls.contains(&"emphasize"), "{calls:?}");
        assert!(calls.contains(&"annotate"), "{calls:?}");
        // Results told the provider: click shown-not-performed, key not
        // performed, annotate executed.
        let rs = result_summaries(&j).join("\n");
        assert!(
            rs.contains("#0: guide mode — shown on screen, not performed"),
            "{rs}"
        );
        assert!(
            rs.contains("#1: guide mode — actuation disabled, not performed"),
            "{rs}"
        );
        assert!(rs.contains("#2: ok"), "{rs}");
    }

    #[tokio::test]
    async fn guide_mode_untargeted_actuation_dropped_only() {
        let (mut lo, fake, _overlay, j) = guide_loop(vec![vec![
            batch(vec![Action::Type(TypeArgs {
                text: "secret".into(),
                consequential: false,
            })]),
            batch(vec![Action::Done {
                summary: "s".into(),
            }]),
        ]]);
        lo.run("task").await.unwrap();
        assert!(fake.journal().is_empty());
        let rs = result_summaries(&j).join("\n");
        assert!(
            rs.contains("guide mode — actuation disabled, not performed"),
            "{rs}"
        );
    }

    #[tokio::test]
    async fn guide_mode_annotate_only_batch_unchanged() {
        let annotate = Action::Annotate(oxkite_core::action::AnnotateArgs {
            kind: oxkite_core::action::AnnotateKind::Pointer,
            target: Target::Point {
                display_id: 0,
                x: 3,
                y: 4,
            },
            ttl_ms: None,
            text: None,
        });
        let (mut lo, _fake, overlay, j) = guide_loop(vec![vec![
            batch(vec![annotate]),
            batch(vec![Action::Done {
                summary: "s".into(),
            }]),
        ]]);
        lo.run("task").await.unwrap();
        assert!(overlay.calls().contains(&"annotate"));
        // No guide-mode rows — nothing was suppressed or rewritten.
        let rs = result_summaries(&j).join("\n");
        assert!(!rs.contains("guide mode"), "{rs}");
        assert!(rs.contains("#0: ok"), "{rs}");
    }

    #[tokio::test]
    async fn guide_mode_permits_inputless_session() {
        let caps = oxkite_core::computer::ComputerCaps {
            input_pointer: false,
            input_keyboard: false,
            ..Default::default()
        };
        let fake = FakeComputer::new();
        fake.set_caps(caps);
        let (sess, _j) = ScriptedSession::new(vec![]);
        let (ui, _uj) = ScriptedUi::approving();
        assert!(
            SessionLoop::new(
                fake.clone(),
                FakeOverlay::new(),
                Box::new(sess),
                SessionInput::default(),
                ui,
                false,
                SessionMode::Guide,
            )
            .is_ok(),
            "guide mode must allow input-less sessions"
        );
        // Same caps + Do still refuses.
        let (sess2, _j2) = ScriptedSession::new(vec![]);
        let (ui2, _uj2) = ScriptedUi::approving();
        assert!(
            SessionLoop::new(
                fake,
                FakeOverlay::new(),
                Box::new(sess2),
                SessionInput::default(),
                ui2,
                false,
                SessionMode::Do,
            )
            .is_err(),
            "do mode must still refuse input-less sessions"
        );
    }

    #[tokio::test]
    async fn steer_texts_reach_session_fifo() {
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (tx, rx) = mpsc::channel::<String>(16);
        // Timed Done — both queued steers drain before the terminal
        // event lands (an untimed Done can win the select race first).
        let (sess, j) = ScriptedSession::timed(vec![(
            50,
            vec![Event::Done {
                summary: "d".into(),
            }],
        )]);
        let (ui, _uj) = ScriptedUi::approving();
        let mut lo = SessionLoop::new(
            fake,
            overlay,
            Box::new(sess),
            SessionInput {
                texts: Some(rx),
                ..Default::default()
            },
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
        tx.send("first".to_string()).await.unwrap();
        tx.send("second".to_string()).await.unwrap();
        let status = lo.run("x").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        let steers = j.steers.lock().unwrap().clone();
        assert_eq!(steers, vec!["first".to_string(), "second".to_string()]);
    }

    #[tokio::test]
    async fn steer_while_paused_reaches_session() {
        // Takeover pause must not gate steering (mid-run-steering ADR):
        // Activity pauses the loop; a steer submitted while paused
        // still forwards to the provider before the terminal event.
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (tx, rx) = mpsc::channel::<String>(16);
        let (iev_tx, iev_rx) = mpsc::channel::<InputEvent>(16);
        let (sess, j) = ScriptedSession::timed(vec![(
            120,
            vec![Event::Done {
                summary: "d".into(),
            }],
        )]);
        let (ui, uj) = ScriptedUi::approving();
        let mut lo = SessionLoop::new(
            fake,
            overlay,
            Box::new(sess),
            SessionInput {
                events: Some(iev_rx),
                texts: Some(rx),
            },
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
        // Pause via activity, then steer while paused — both queue
        // before the timed Done lands.
        iev_tx.send(InputEvent::Activity).await.unwrap();
        tx.send("during pause".to_string()).await.unwrap();
        let status = lo.run("x").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        assert_eq!(j.steers.lock().unwrap().clone(), vec!["during pause"]);
        assert!(uj.statuses.lock().unwrap().contains(&SessionStatus::Paused));
    }

    #[tokio::test]
    async fn steer_during_held_review_still_reaches_session() {
        // consequential batch → gate review; a steer mid-review must
        // still reach the provider (steer-is-always-live ADR).
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (tx, rx) = mpsc::channel::<String>(16);
        let (sess, j) = ScriptedSession::timed(vec![(
            20,
            vec![
                batch(vec![click(1, 1, true)]),
                Event::Done {
                    summary: "d".into(),
                },
            ],
        )]);
        let (ui, _uj) = ScriptedUi::approving();
        let mut lo = SessionLoop::new(
            fake,
            overlay,
            Box::new(sess),
            SessionInput {
                texts: Some(rx),
                ..Default::default()
            },
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
        // The steer lands before the provider's batch — either way it
        // must be delivered by loop end.
        tx.send("redirect".to_string()).await.unwrap();
        let status = lo.run("x").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        assert!(j.steers.lock().unwrap().iter().any(|s| s == "redirect"));
    }

    #[tokio::test]
    async fn closed_text_channel_does_not_wedge() {
        let fake = FakeComputer::new();
        let overlay = FakeOverlay::new();
        let (tx, rx) = mpsc::channel::<String>(16);
        drop(tx); // bar died mid-session — the loop must pend, not exit
        let (sess, _) = ScriptedSession::new(vec![vec![Event::Done {
            summary: "d".into(),
        }]]);
        let (ui, _uj) = ScriptedUi::approving();
        let mut lo = SessionLoop::new(
            fake,
            overlay,
            Box::new(sess),
            SessionInput {
                texts: Some(rx),
                ..Default::default()
            },
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
        let status = tokio::time::timeout(Duration::from_secs(5), lo.run("x"))
            .await
            .expect("closed text channel must not wedge the loop")
            .unwrap();
        assert_eq!(status, SessionStatus::Done);
    }
}

#[cfg(test)]
mod degrade_tests {
    //! WI-0018 AC4 — loop surfaces a new warning once, suppresses
    //! repeats, and emits a recovery line when it clears.
    use super::*;
    use oxkite_core::computer::Observation;
    use oxkite_core::fake::{FakeComputer, FakeOverlay};

    fn loop_with(
        obs: Vec<Observation>,
    ) -> (
        SessionLoop<FakeComputer, FakeOverlay, crate::testkit::ScriptedUi>,
        std::sync::Arc<crate::testkit::UiJournal>,
    ) {
        let fake = FakeComputer::new();
        for o in obs {
            fake.push_observation(o);
        }
        let (sess, _sj) = crate::testkit::ScriptedSession::new(vec![]);
        let (ui, j) = crate::testkit::ScriptedUi::approving();
        let lo = SessionLoop::new(
            fake,
            FakeOverlay::new(),
            Box::new(sess),
            SessionInput::default(),
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
        (lo, j)
    }

    fn warn_obs() -> Observation {
        Observation {
            frame: None,
            ax: None,
            displays: Vec::new(),
            warnings: vec!["capture failed: xcb protocol error".into()],
        }
    }

    #[tokio::test]
    async fn warning_warns_once_then_recovers() {
        let (mut lo, j) = loop_with(vec![
            warn_obs(),
            warn_obs(),
            Observation {
                frame: None,
                ax: None,
                displays: Vec::new(),
                warnings: Vec::new(),
            },
        ]);
        lo.observe().await;
        lo.observe().await;
        lo.observe().await;
        let warns = j.warns.lock().unwrap().clone();
        assert_eq!(
            warns,
            vec!["capture failed: xcb protocol error".to_string()],
            "one warn only — deduped: {warns:?}"
        );
        let chunks = j.chunks.lock().unwrap().clone();
        assert!(
            chunks.iter().any(|c| c.contains("recovered")),
            "recovery chunk: {chunks:?}"
        );
    }
}

#[cfg(test)]
mod perception_tests {
    //! WI-0019 AC3 — Outcome.data reaches Prompt.results[i].data.
    use super::*;
    use oxkite_core::computer::{Outcome, OutcomeData};
    use oxkite_core::fake::FakeOverlay;

    #[tokio::test]
    async fn perception_data_reaches_result() {
        let fake = oxkite_core::fake::FakeComputer::new();
        fake.push_act_outcomes(vec![Outcome {
            index: 0,
            ok: true,
            error: None,
            diff: None,
            data: Some(OutcomeData::Point { x: 42, y: 24 }),
        }]);
        let (sess, j) = crate::testkit::ScriptedSession::new(vec![vec![
            crate::testkit::batch(vec![oxkite_core::action::Action::CursorPosition]),
            crate::testkit::batch(vec![oxkite_core::action::Action::Done {
                summary: "done".into(),
            }]),
        ]]);
        let (ui, _uj) = crate::testkit::ScriptedUi::approving();
        let mut lo = SessionLoop::new(
            fake,
            FakeOverlay::new(),
            Box::new(sess),
            SessionInput::default(),
            ui,
            false,
            SessionMode::Do,
        )
        .unwrap();
        let status = lo.run("check cursor").await.unwrap();
        assert_eq!(status, SessionStatus::Done);
        // Second prompt carries the perception datum.
        let data = j.result_data.lock().unwrap();
        assert!(
            data.iter()
                .flatten()
                .any(|d| matches!(d, OutcomeData::Point { x: 42, y: 24 })),
            "prompt result_data: {data:?}"
        );
    }
}
