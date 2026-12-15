# Brainstorm: tool surface shape + capability probe + fallback mode

## Q1: what do we put in `tools[]`?

### Option A — single `computer` tool, `actions: []` arg (batched)

```json
{"type":"function","function":{"name":"computer","description":"…",
 "parameters":{"type":"object","properties":{"actions":{"type":"array","items":<Action schema>}}}}}
```

`parameters` generated via `schemars::schema_for!(ActionBatchArgs)` — schema and Rust types can never drift.

- Mirrors SkyDive's `computer.commands` and OpenAI's batched `computer_call.actions[]` — strong models batch speculative steps, halving round-trips.
- One `tool_call` ↔ one `ActionBatch` ↔ one `Event::ActionBatch` — executor dispatch is exactly the WI-1 unit.
- **Con**: small models (Ollama 7–14B) emit malformed nested JSON more often — deeper the schema, worse the reliability.

### Option B — per-action tools (`left_click`, `type`, `scroll`, …)

OSWorld/Anthropic-computer-tool style. Each tool = one action variant; a turn's parallel `tool_calls[]` assemble into the batch.

- Best small-model reliability (flat schemas).
- **Cons**: ordering across parallel tool_calls is technically unordered in the spec (providers mostly preserve order, but it's not contractual) — batches become best-effort; ~15 tool definitions is prompt bloat; no atomic "batch boundary" marker.

### Option C — hybrid: batched primary, per-action fallback via probe

Ship `computer` batched as the primary surface; if the capability probe says the model can't handle it, flip `tools[]` to the per-action set (same deserializer — per-action calls get wrapped into a one-action batch).

- **Pros**: capability where it exists, reach where it doesn't — the honest-degradation pattern the codebase already uses (`ComputerCaps`).
- **Cons**: two surfaces to test; per-action ordering caveat remains (mitigate: fallback mode also instructs sequential, one call per turn).

## Q2: capability probe

At `Session::start` (or first prompt): a minimal exchange — system prompt + "reply with a tool call" — judge:

- valid `tool_call` w/ parseable args → **tool mode (batched)**
- tool_call but repeatedly malformed (retry once) → **per-action tool mode**
- content-only / refuses tools → **JSON-prompt mode**: system prompt demands a bare JSON array of actions in message content; adapter extracts via strict fence/brace scan + serde validation. Errors → `Event::Error` after one retry.
- Endpoint errors (404/501 on `tools` field — some minimal servers) → JSON-prompt mode directly.

Probe result is cached on the session, surfaced as `Event::Status`/`Chunk` for the UI ("mode: tools").

## Q3: no-tool JSON mode output parsing

Strict: extract first `[`…`]` balanced block from content, `serde_json::from_str::<Vec<Action>>`. One retry with a corrective user message on failure, then `Event::Error`. Never regex-guess partial JSON into actions.

## Convergent recommendation

**C for tools, probe as designed, strict JSON fallback.** Implementation cost of the per-action surface is bounded (~15 thin schema wrappers around the same `Action` variants).
