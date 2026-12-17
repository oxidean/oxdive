---
covers:
  - crates/oxkite-core/src/safety/**
  - crates/oxkite-core/src/lib.rs
  - crates/oxkite/src/computer/mod.rs
  - crates/oxkite/src/computer/linux/mod.rs
  - crates/oxkite/src/computer/linux/x11.rs
  - crates/oxkite/src/computer/linux/portal.rs
  - crates/oxkite/src/computer/linux/wayland_wlr.rs
  - crates/oxkite/tests/**
---
# WI-0005 spec — action executor + safety gate

Consumes `ExecRecord::NeedsReview` (shipped in WI-0001): a `SafetyGate`
decides per held action, the session loop (WI-0006) applies the
verdicts. Also ships takeover detection (user-input activity signal)
and the stop semantics contract.

Decisions of record: `safety-gate-placement`, `approval-model`,
`takeover-detection`, `gate-ownership` ADRs.

## Scope

### In

**`oxkite-core` — `src/safety/` module** (deps: serde + tokio only):

- `ActionClass` — `Pointer | Drag | Scroll | Type | Key` (actuation
  classes; `from(&Action)` maps variants, non-actuation → `None`).
- `Grant { action_class: ActionClass, app: String }` — session-scoped
  approval memory; `app` = focused-app identity or `"*"`.
- `Verdict` — `Allow | Deny | NeedsUser`.
- `SafetyGate` — pure state machine:
  - `decide(&Action) -> Verdict` — non-consequential → `Allow`;
    consequential → `Allow` if a matching grant exists else `NeedsUser`.
  - `approve(action, app)` — records `Grant {class(action), app}`.
  - `deny()` — marks the pending review denied (caller drops tail).
  - `halt()` — terminal state; `decide` afterwards → `Deny`.
  - `takeover_active(bool)` — while takeover is active, `decide`
    defers (`NeedsUser` stays queued; callers pause, don't submit).
- `ReviewRequest { index: usize, action: Action }` — what the UI
  renders (via `Event::Permission` in WI-6).
- `GateRunner` — the tested glue over `Vec<ExecRecord>`:
  `process(records, gate) -> GateOutcome { executed: Vec<ExecRecord>,
  review: Vec<ReviewRequest>, approved_tail: ActionBatch }`.
  `approved_tail` = held actions the gate now allows — the loop
  dispatches it to `Executor::run_approved` (WI-0006 correction:
  resubmitting through `run_batch` re-splits on `consequential`,
  re-holding the same actions in an infinite review loop).
- Injection hook: `InjectionSignal { kind, excerpt }` +
  `flag_suspicious(&str) -> Option<InjectionSignal>` — small pattern
  list ("ignore previous instructions", tool-call-shaped strings, etc.).

**`oxkite` bin — `computer/` substrate:**

- `Hotkey` trait → **`InputEvents`**: `listen() ->
  Result<mpsc::Receiver<InputEvent>>`;
  `InputEvent::{Chord(u32), Activity}` — `Chord` ids unchanged
  (0 summon, 1 Esc×2), `Activity` = unclaimed user input.
- `ActuationLog` — shared `Arc<Mutex<VecDeque<(Instant, ActKind)>>>`
  (cap ~512): `X11Input` records each synthesized event; the events
  leg drops raw events matching a log entry within 50 ms.
- `x11.rs`: `RdevHotkey` → `RdevInputEvents` — one `rdev::listen`
  thread feeding `ChordTracker` AND the activity detector.
- `portal.rs`: `PortalHotkey` → `PortalInputEvents` — emits `Chord`
  only (no raw stream exists on Wayland).
- `linux/mod.rs`: rename wiring; `hotkey_events()` → `input_events()`;
  `ComputerCaps` unchanged (absent leg = takeover unsupported).

### Out

- Permission-prompt UI (WI-0004 bar), session-loop wiring (WI-0006),
  persistent grants/policy file (WI-0010), model-side injection
  screening, Wayland pointer-poll fallback, "keep focus" typing mode.

## Acceptance criteria

1. `cargo test -p oxkite-core` covers: decide paths (allow / grant-hit /
   needs-user / halted→deny), approve→grant-hit on same class+app,
   deny, takeover-active deferral, `flag_suspicious` positive+negative.
2. `GateRunner` hermetic test: batch `[click, type(consequential),
   key]` → executed click, `ReviewRequest` for type, key in
   `approved_tail` after approve → resubmission order preserved.
3. `ChordTracker`/activity detector hermetic test: synthetic rdev feed
   — chord fires id 1 on Esc×2; raw keypress emits `Activity`; event
   matching `ActuationLog` entry within window emits nothing.
4. `cargo clippy --workspace --all-targets -- -D warnings`,
   `cargo fmt --check`, `cargo deny check`, `cargo doc` — clean.
5. `cargo check -p oxkite-core` on windows target still passes
   (portability invariant — no new OS deps in core).
6. X11 `input_events()` stream preserves chord behavior — existing
   gated tests still pass under xvfb.
