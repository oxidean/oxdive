# Decision: results channel — `Prompt.results` (amends provider-spi)

Status: accepted 2026-12-15 (WI-0006 brainstorming).
Options analysis: `work/active/WI-0006-*/artifacts/brainstorm-results-channel.md`.
Amends: `context/decisions/provider-spi.md` (additive).

## Decision

`Prompt` gains a third field:

```rust
pub struct Prompt {
    pub text: String,
    pub observation: Option<Observation>,
    /// Results of the most recently executed batch — the loop fills this
    /// after `GateRunner` settles. `None` = no pending results.
    pub results: Option<Vec<TurnResult>>,
}

pub struct TurnResult {
    /// Provider's call identifier (tool_call_id) — neutral name since
    /// ACP/REST adapters map it or ignore it.
    pub call_id: String,
    pub ok: bool,
    pub error: Option<String>,
    /// Human-readable summary the provider can inline ("clicked OK").
    pub summary: String,
}
```

Each adapter maps `results` to its native wire shape: `role:"tool"`
messages for chat-completions, a synthesized follow-up user message for
ACP agents, ignored by Devin REST. `steer` remains purely user-redirect.

## Rationale

- First-class and type-checked — results are structurally different from
  user text (call ids, ok/error per action) and deserve a real type.
- Additive `Option` field — every existing call site keeps compiling.
- Cheaper than a fourth `Session` lifecycle method (`report()`) that
  every transport would map to a prompt-shaped payload anyway.

## Rejected alternatives

- `steer` carrying a serialized JSON marker — stealth protocol, type
  collisions with real user steering.
- `Session::report()` — equal contract weight, maps to the same payload
  shape in every transport; adds API surface for no gain.
- Adapter re-observes after a signal — reintroduces the rejected
  adapter-internal loop and still needs a results channel for the
  signal itself.

## Risks accepted

- The core contract grows one provider-flavored field; `TurnResult`
  stays transport-neutral in naming so future adapters don't inherit
  chat-completions vocabulary.
