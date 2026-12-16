# Decision: orchestrator-driven agent loop in `session.rs`

Status: accepted 2026-12-15 (WI-0006 brainstorming).
Options analysis: `work/active/WI-0006-*/artifacts/brainstorm-loop-ownership.md`.

## Decision

The agent loop lives in the bin's **`session.rs`** as an orchestrator over
the shipped contracts. It owns: `computer.observe()` →
`session.prompt(Prompt{text, observation, results})` → drain `Event`s →
`Executor::run_batch` → `GateRunner::process` → re-dispatch tails →
feed results back → repeat until `Done`/`Error`/cancel.

Provider adapters are **pure conversation state machines**: the compat
`Session` maintains `messages[]` and the HTTP transport and translates
`tool_calls` ↔ `Event::ActionBatch`; it never touches `Computer`,
`Executor`, or the gate.

## Rationale

- It's the only shape that generalizes: ACP and Devin-REST providers
  *can't* own a Computer, so a shared orchestrator is required anyway.
- `Prompt.observation` and the `gate-ownership` ADR's loop-driven
  re-dispatch were designed for exactly this.
- Steering/cancel/takeover/halt exist in one place, not per-provider.
- Two clean test seams: `FakeComputer` + scripted `Session` exercises
  the loop without HTTP; mock-HTTP exercises the adapter without the
  loop.

## Rejected alternatives

- Adapter-internal loop (provider owns Computer+Executor) — splits gate
  and review UX, can't generalize to ACP/REST.
- Hybrid injection (`Arc<dyn Computer>` in `SessionCfg`) — same contract
  weight, worse semantics (takeover/injection signals live in the
  substrate, not the conversation).

## Risks accepted

- `session.rs` becomes the highest-complexity module in the bin; mitigated
  by the FakeComputer+scripted-session test seam and the gate's pure
  table-driven design.
