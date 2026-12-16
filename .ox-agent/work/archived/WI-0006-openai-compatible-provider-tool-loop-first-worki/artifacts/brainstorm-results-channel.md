# Brainstorm: how do executed Outcomes get back to the model?

## The gap

`Session` exposes `prompt(Prompt)`, `steer(String)`, `cancel`. After the loop executes an `ActionBatch`, the provider needs `role:"tool"` messages `{tool_call_id, content}` carrying per-action results (and usually a fresh observation). No first-class channel exists — WI-1's one contract gap.

## Option A — extend `Prompt` with a structured results payload (core contract change)

```rust
pub struct Prompt {
    pub text: String,
    pub observation: Option<Observation>,
    pub results: Option<Vec<TurnResult>>,   // new
}
pub struct TurnResult { pub tool_call_id: String, pub ok: bool, pub error: Option<String>, pub summary: String }
```

The loop fills `results` after each batch; every provider adapter maps it to its native shape (`role:"tool"` messages for compat, a follow-up user message for ACP agents, ignored by Devin REST). `observation` still carries the fresh frame/AX.

**Pros**: first-class, type-checked, transport-neutral; `TurnResult` is small and serde-able so adapters serialize it however their wire wants. `steer` stays purely user-redirect. Spec-side: one additive field — `Option` keeps every existing call site compiling.
**Cons**: touches the shipped core contract (needs provider-spi ADR amendment); `tool_call_id` is a compat-flavored name on a generic type (call it `call_id` to stay neutral).

## Option B — `steer` carries serialized results

Loop JSON-encodes results into `steer`'s string; adapter pattern-matches a prefix.

**Pros**: zero contract change. **Cons**: stealth protocol — steering text and machine payloads share a channel; a user's actual steer message could collide; ugly, untyped, unreviewable. Rejected.

## Option C — `Event`-reversed channel / `Session::report(results)`

New `async fn report(&self, results: Vec<TurnResult>)` on `Session`.

**Pros**: clean semantics — prompt = user/loop intent, report = tool results. **Cons**: contract change of equal weight to A, but ACP adapters can't always express it either (ACP agents get results implicitly via their own tool calls — for them `report` is a synthesized user message, identical to what `Prompt.results` would produce). Adds a fourth lifecycle method for something that *is* prompt data in every transport. Slightly heavier than A for no gain.

## Option D — the orchestrator never reports; adapter re-observes itself

Adapter calls `computer.observe()` internally after being told "your batch ran".

**Cons**: adapter now owns the substrate (Option B loop-ownership, already rejected), and "tell the adapter the batch ran" is itself a results channel — circular.

## Convergent recommendation

**Option A**: `Prompt.results: Option<Vec<TurnResult>>` with `TurnResult {call_id, ok, error, summary}`; amend `provider-spi.md` with a one-paragraph addendum in the same WI. `None` = no pending results — all current call sites unaffected.
