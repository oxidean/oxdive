# Decision: pure-policy gate, loop-driven re-dispatch; stop/injection semantics

Status: accepted 2026-12-15 (WI-0005 brainstorming).
Options analysis: `work/active/WI-0005-*/artifacts/brainstorm-stop-ownership.md`.

## Decision

- **`SafetyGate` is a pure state machine** — `decide(action, grants)
  → Verdict::{Allow, Deny, NeedsUser}`; no async, no Executor
  dependency. `GateRunner` (also core) is the tested glue the session
  loop calls: consumes `Vec<ExecRecord>` → emits
  `ReviewRequest`s/`Event::Permission`, applies verdicts, returns the
  approved tail for the loop to re-submit to `Executor::run_batch`.
- Re-dispatch is **iterative**: an approved tail containing another
  consequential action re-splits in the next `run_batch` call — no
  recursion inside the gate.
- **Esc×2 = terminal** — `Session::cancel`, drain pending, gate enters
  `halted` (all later submissions return terminal records). No
  "stop actuation only" third state.
- **Takeover = `Paused`** — pause on user activity, resume on quiet
  debounce; never cancels the session.
- **Injection guard** ships as a minimal hook: `InjectionSignal`
  enum + `flag_suspicious(&str)` pattern-list check (instruction-
  shaped strings in screen/provider text) surfacing a warning event.
  Model-side screening stays a provider-WI concern.

## Rationale

- A pure gate is table-testable — every verdict path covered without
  async machinery; the hard bugs live in the *wiring*, which
  `GateRunner` tests exercise with `FakeComputer`.
- Gate-owns-dispatch would need Executor + substrate timing inside the
  gate, and nested re-splits become recursion — the loop's
  iterate-and-resubmit shape is strictly simpler.
- Single-stop-instead-of-cancel invents a third state SkyDive doesn't
  have; Esc×2 terminal + takeover pause covers the real cases.
- Injection hook now costs ~50 lines and gives providers a warning
  channel; deferring the deep path keeps WI-5 bounded.

## Rejected alternatives

- Gate re-dispatches approved tails itself — nested split recursion,
  async+substrate coupling inside a policy machine.
- Third "halt actuation" stop state — unlearnable UX.
- Full injection screening now — out of WI-5 scope; provider concern.

## Risks accepted

- `GateRunner` + loop wiring correctness isn't proven until WI-6
  integration; mitigated by FakeComputer-driven tests of the full
  review→approve→resubmit cycle in WI-5.
