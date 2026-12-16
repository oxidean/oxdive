# WI-0020 discovery — JsonPrompt schema communication + done ergonomics

## Findings

1. **Schema never reaches the model.** `JSON_MODE_ADDENDUM`
   (compat/mod.rs:36) says "Action variants and fields follow the
   same schema as the `computer` tool's `actions` items" — but in
   JsonPrompt mode `tools:None` is sent, so the model never sees the
   schema. It must guess variant names + field shapes. Live evidence
   (WI-0017 run): the model emitted `mouse_move`/`dx/dy` →
   `Action::Unknown` tolerated as ok → wasted corrective turns.
   Fix space: inline the action variant list + required fields into
   the addendum (compact enumeration, not the full JSON schema).

2. **`done.summary` required.** `DoneToolArgs{ summary: String }`
   (tools.rs:138) — a bare `{"action":"done"}` fails to deserialize,
   costs a corrective turn (live evidence: 2 turns). Fix: summary
   optional (`Option<String>` or `#[serde(default)]`), matching the
   Action::Done shape's tolerance — Action::Done itself requires
   `summary: String` too (action.rs) — decide where the default
   lands (Action vs the compat parse path).

## Adjacent surfaces

- `extract_json_actions` (tools.rs) parses the JsonPrompt reply;
  `Action::Unknown` tolerated is already deliberate (unknown-variant
  tolerance) — but the model SHOULD be told the valid set up front.
- `GUIDE_MODE_ADDENDUM` enumerates allowed variants by name — the
  same inline-enumeration pattern already exists and works.
- Wire: `extract_json_actions` accepts fenced/prose-wrapped arrays —
  keep tolerance.
