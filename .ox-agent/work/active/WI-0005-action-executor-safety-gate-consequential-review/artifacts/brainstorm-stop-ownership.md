# Brainstorm: stop semantics + gate↔loop ownership + injection guard

## Stop semantics

SkyDive: Esc×2 = task ends. Single-stop-halts-actuation doesn't exist
there; adding it invents a third state users must learn.

- **Esc×2 (chord id 1) → `Session::cancel()`** — terminal: drop pending
  `NeedsReview`, drain queued substrate actions, cancel provider
  stream. In-flight `act` can't un-press keys — the contract is
  "nothing further is submitted".
- **Takeover → `Paused`, not cancel** — resume on quiet period or
  explicit Resume in the bar (WI-0004 renders it; WI-5 emits the
  signal).
- Gate itself gets `halted` state: once stopped, all subsequent
  submissions return a terminal record — providers can't re-arm a dead
  session.

## Gate ↔ session-loop ownership

**A. Gate re-dispatches**: `gate.review(records)` → on approve, gate
calls `executor.run_batch(remainder)` itself. Loop sees final records.
- + One call site, gate owns the whole review→resume transaction.
- − Gate now depends on Executor + substrate timing; harder to test;
  nested batch splitting (remainder may contain ANOTHER consequential
  action → recursion).

**B. Loop-driven**: gate is a pure policy machine —
`decide(action, grants) → Verdict::{Allow, Deny, NeedsUser}`; the
session loop renders `Event::Permission`, applies grants, and
re-invokes `executor.run_batch` on the approved tail.
- + Gate is pure/harmetic — table-driven tests, no async.
- + Re-dispatch naturally re-splits at the next consequential action
  (no recursion — the loop iterates).
- − Loop holds more wiring — but the loop is WI-6's job anyway; WI-5
  ships the machine + its unit tests.

**Recommendation: B.** The gate decides; the loop acts. WI-5 delivers
`SafetyGate` (state machine) + `ReviewRequest`/`Verdict` types +
the `NeedsReview`-consuming glue as a tested `GateRunner` helper the
WI-6 loop calls per batch.

## Injection guard — scope call

PLAN.md lists it in the safety crate; WI-5's title doesn't. Minimal
honest slice: an `InjectionSignal` enum + a `flag_suspicious(text)`
heuristic hook in the gate (pattern-list on screen/provider text:
"ignore previous instructions", tool-call-shaped strings in AX text)
feeding `Event::Chunk`-adjacent warnings. Deep detection (model-side
screening) is a provider concern — defer.

**Recommendation:** ship the hook + a small pattern list now (~50
lines, cheap), defer model-side screening to provider WIs.
