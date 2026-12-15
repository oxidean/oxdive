# Brainstorm: who owns the agent loop?

## Question

Where does observe→think→act live for the compat provider?

## Option A — orchestrator-driven (`session.rs` drives; provider is a pure conversation adapter)

The `SessionLoop` (bin's `session.rs`) owns: `computer.observe()` → `session.prompt(Prompt{text, observation})` → drain `Event`s → `Executor::run_batch` → `GateRunner::process` → resubmit tails → send results back into the session → repeat until `Done`/`Error`/cancel.

The compat `Session` is stateful but *dumb about the desktop*: it maintains `messages[]`, issues HTTP calls, translates `tool_calls` → `Event::ActionBatch`, and accepts whatever text/observation the orchestrator hands it next. It never touches `Computer`, `Executor`, or the gate.

**Pros**
- Consistent with the shipped SPI: `Prompt.observation` exists precisely for this; ACP/REST/gui-model providers can't own a Computer anyway, so orchestrator-driven is the only shape that generalizes across all four transports.
- Gate ownership stays where `gate-ownership.md` put it: the *loop* calls `GateRunner::process` and re-dispatches; an adapter-internal loop would force the gate inside provider code or split review UX across two places.
- Steering/cancel/halt/takeover live in exactly one place — `session.rs` — instead of being re-implemented per provider.
- `FakeComputer` + scripted provider events test the loop without HTTP; mock-HTTP tests the adapter without the loop. Two clean seams.

**Cons**
- The results channel problem (next artifact): chat-completions expects `role:"tool"` messages; the SPI has no first-class results path — needs a contract extension.

## Option B — adapter-internal loop (provider owns a `Computer` + `Executor` handle)

`SessionCfg` gains substrate handles; the adapter loops internally and emits only status/chunk events.

**Pros**: each provider is turnkey (`start` → done); no orchestrator to get wrong.
**Cons**: gate/gate-UI must move inside or be shared awkwardly; the SPI's `Event::Permission` becomes dead weight; ACP can't reuse the orchestrator at all → two loop implementations forever; breaks the crate-topology intent (`session.rs` orchestration module exists already).

## Option C — hybrid (adapter loops internally, but through injected traits)

`SessionCfg` gets `Arc<dyn Computer>` + `Arc<dyn GateHooks>`; adapter still emits events.

**Cons**: same contract weight as A with worse semantics — the provider now needs injection-guard/takeover signals too, which live in the substrate, not the conversation. Worst of both.

## Convergent recommendation

**Option A** — it's not really a fork: both cited ADRs pre-decided it. This artifact records the confirmation. The real design surface is the results channel (next file).
