# Decision: compat tool surface — batched `computer` tool + probe-driven fallback modes

Status: accepted 2026-12-15 (WI-0006 brainstorming).
Options analysis: `work/active/WI-0006-*/artifacts/brainstorm-tool-surface.md`.

## Decision

The compat provider exposes **one `computer` function tool** whose
`parameters` is `{actions: [<Action schema>]}` generated with
`schemars::schema_for!` — the wire schema and `Action` can never drift.
One `tool_call` = one `ActionBatch` = one `Event::ActionBatch` (the
WI-1 dispatch unit; mirrors SkyDive's `computer.commands` and OpenAI's
batched `computer_call`).

**Capability probe** at session start (minimal tools[] exchange,
cached on the session, surfaced to UI as a status/chunk):

- valid parseable tool_call → **batched tool mode** (primary)
- tool_call but repeatedly malformed after one retry → **per-action
  tool mode**: `tools[]` flips to flat per-action functions
  (`left_click`, `type`, …) that deserialize into one-action batches;
  prompt instructs sequential calls (parallel `tool_calls` ordering is
  not contractual)
- content-only / endpoint rejects `tools` → **JSON-prompt mode**: system
  prompt demands a bare JSON array of actions; adapter extracts the
  first balanced `[…]`, `serde_json` validates, one corrective retry,
  then `Event::Error`

## Rationale

- Batched primary preserves the speculative-execution unit and halves
  round-trips on capable models.
- Small-model reality (Ollama 7–14B): flat schemas degrade gracefully;
  the probe makes the degradation automatic and honest — same
  `ComputerCaps`-style philosophy as the substrate.
- Per-action surface is ~15 thin wrappers over the same `Action`
  variants — bounded cost.

## Rejected alternatives

- Batched only — locks out half the local-model population.
- Per-action only — loses atomic batching + ordering guarantees on
  strong models; prompt bloat.
- Auto-vision in the probe — vision isn't reliably probeable; separate
  `extra["vision"]` flag handles it (see `compat-transport`).

## Risks accepted

- Three adapter paths to test; mitigated by shared deserialization and
  wiremock fixture coverage of all three modes.
