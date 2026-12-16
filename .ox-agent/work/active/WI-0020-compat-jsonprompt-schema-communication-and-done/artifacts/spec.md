# Spec — WI-0020: JsonPrompt schema communication + done ergonomics

Intent: JsonPrompt-mode models get told the real action set up front,
and a bare `done` works. Governing ADRs:
`jsonprompt-schema-enumeration`, `done-wire-ergonomics`.

## Contracts

1. **`ACTION_VARIANTS` const** (action.rs): compact inline
   enumeration of every action variant + key fields —
   `wait{ms} | left_click{target} | right_click{target} | double_click
   {target} | move{target} | drag{from,to} | scroll{target,dx,dy} |
   key{key,modifiers?} | type{text} | annotate | pointer_emphasis |
   clear_annotations | ask_user{question} | screenshot |
   cursor_position | done{summary?}` plus a target-shape line (AX
   selector `{role,name?,path?,bounds_hint?}` OR point
   `{display_id,x,y}`). A unit test asserts every `Action` variant's
   serde tag name appears in the string.

2. **Addendum** (`JSON_MODE_ADDENDUM`): gains `ACTION_VARIANTS`
   inline + the target note — replaces the "same schema as the
   `computer` tool" hand-wave (the schema is never sent in this mode).

3. **`done` wire tolerance**: `Action::Done.summary` and
   `DoneToolArgs.summary` gain `#[serde(default)]` — a bare
   `{"action":"done"}` or `{"name":"done","arguments":"{}"}`
   deserializes with `summary:""`. Type keeps `String`.

4. **Unknown feedback**: the corrective path for a failed parse
   should name what it rejected — verify `extract_json_actions`'s
   error text names the bad variant; if generic, append the variant
   token found. (Verify-only AC — likely already true.)

## Non-goals

BatchedTools-mode schema changes (tools are already sent there);
new actions; JsonPrompt-mode tool_calls.

## Acceptance criteria

- AC1: `ACTION_VARIANTS` completeness test — every Action serde tag
  present.
- AC2: addendum contains the enumeration (string assert).
- AC3: bare `{"action":"done"}` parses → `Done{summary:""}`;
  `extract_json_actions` on a bare-done array succeeds.
- AC4: tool-call `done` with `{}` args parses.
- AC5: unknown-variant corrective text names the rejected variant
  (or the missing field) — verify; patch if generic.
- AC6: live WSLg+Ninfer JsonPrompt-mode session (pinned
  `tool_mode:"jsonprompt"`): model emits only valid variants, bare
  or summarized done, session completes in ≤2 turns.
