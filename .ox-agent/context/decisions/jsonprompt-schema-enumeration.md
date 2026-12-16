# Decision: JsonPrompt models get the action set as inline enumeration

Status: accepted 2026-12-16 (WI-0020 brainstorming).

## Decision

`JSON_MODE_ADDENDUM` gains a compact inline enumeration of every
action variant + its fields (the `GUIDE_MODE_ADDENDUM` pattern),
plus the target-shape note (AX selector OR `display_id,x,y` point).
The enumeration lives as `const ACTION_VARIANTS: &str` beside the
`Action` enum in action.rs, with a test asserting every serde
variant name appears — the list cannot drift silently.

## Why

- In JsonPrompt mode `tools:None` is sent — the model never sees
  the schema the addendum references; it hallucinated
  `mouse_move`/`dx_dy` live (WI-0017 run → tolerated `Unknown`).
- A compact enumeration outperforms a JSON-schema dump for LLMs and
  costs ~15 lines.
- `const` + completeness test beats hand-maintained drift.

## Rejected

- Embed the `actions` JSON schema verbatim: noisy, worse than a
  list for model adherence.
- Send `tools` anyway: contradicts the mode — the endpoint can't
  honor tool_calls.
