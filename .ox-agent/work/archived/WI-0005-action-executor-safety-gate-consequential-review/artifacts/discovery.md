# WI-0005 discovery — action executor + safety gate

## What's already shipped (WI-0001/WI-0002) the gate builds on

- `Action::consequential()` — provider-flagged flag on every actuation
  variant; `RequestPermission` is always consequential
  (`crates/oxdive-core/src/action.rs:306`).
- `ExecRecord::NeedsReview` — `Executor::run_batch` splits the batch at
  the first consequential action; it and everything after return
  `NeedsReview` unexecuted. **This record is the gate's input** —
  today it stalls forever (documented accepted risk in
  `decisions/executor-dispatch.md`).
- `Event::Permission { action, reason }` — provider→UI review surface,
  classified "sacred" (never dropped under backpressure).
- `Session::cancel` + `SessionStatus::Paused` — stop and takeover
  targets already in the `Session` trait.
- `hotkey_events()` — chord ids: 0 = `Ctrl+Alt+Space` summon,
  1 = `Esc`×2 stop. Esc×2 delivery is already real on X11
  (`x11.rs:400`); portal GlobalShortcuts on Wayland.
- `Action::AskUser`/`Done` route to `ExecRecord::Control` — the session
  loop consumes; gate is adjacent to that consumer.

## Placement — already decided, don't relitigate

`decisions/crate-topology.md` names "safety-gate types" as core
content and defers new crates to the promotion rule ("a second
consumer exists"). PLAN.md's `oxdive-safety` crate is the *target*
shape, not current law — brainstorm may propose promotion if a real
second consumer appears (e.g. MCP server reusing the gate).

## Substrate gap — takeover detection has no signal

- `Hotkey`/`hotkey_events()` emits **only matched chords**. No raw
  user-input-activity stream exists.
- X11 leg already runs `rdev::listen` — it sees ALL events including
  enigo/XTest-synthesized ones (indistinguishable at the X level).
  Takeover detect therefore needs **agent-actuation suppression**:
  correlate raw events against a timestamped actuation log
  (input-leg-side marker or time-window correlation).
- Wayland: **no raw input listening exists by design** — portals offer
  nothing. Honest options: pointer-position polling fallback,
  or `caps`-reported "takeover unsupported" (fits the
  honest-degradation contract in `ComputerCaps`).
- Where the signal lives is a decision point: extend `Hotkey` leg with
  an activity stream vs a separate `UserActivity` leg vs
  `Computer::activity_events()`.

## SkyDive parity semantics (research/skydive.md)

- Consequential actions pause a few seconds + ask for review
  (send/delete/share classes).
- User moving mouse / typing **pauses** the agent; agent retakes the
  pointer when the user stops (PLAN.md row: "actuation pauses while
  user input is active" — logical ownership, not a second cursor).
- Esc×2 or Stop **ends the task** — terminal, not pause.
- "Keep focus" typing mode = lets user type while it controls other
  apps — polish, defer to WI-0010.

## Scope edges to decide (brainstorm)

- **Approval model**: ask-once vs per-domain "always allow" grants
  (PLAN.md: "per-domain policy rules"). What is a domain — action
  variant, target app, AX role?
- **Stop granularity**: Esc×2 = cancel session; does single-stop only
  halt actuation? In-flight `act` can't un-press keys — semantics are
  drain-pending + cancel session.
- **Injection guard**: named in PLAN.md's safety crate but NOT in
  WI-5's title — minimal hook now vs defer.
- **Gate ↔ session-loop wiring**: gate consumes `NeedsReview`, renders
  `Event::Permission`, re-queues approved remainder — does the gate
  own re-dispatch (call `run_batch` again) or return decisions for the
  loop to apply?

## Constraints

- `test-support` fakes only — `FakeComputer`/`FakeOverlay` exist;
  a `FakeActivitySource` analog may be needed for takeover tests.
- Bounded-channel contract: gate events are sacred (Permission class),
  activity stream is droppable/coalesceable (like Chunk/Frame).
- Hermetic tests where possible; display-gated where not
  (`substrate-testing.md` convention — env-gated `#[ignore]` + CI xvfb).
