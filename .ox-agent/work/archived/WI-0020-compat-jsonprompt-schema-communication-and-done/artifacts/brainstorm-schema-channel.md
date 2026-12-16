# Brainstorm — how the action schema reaches JsonPrompt models

## Option A — inline enumeration in the addendum (recommended)

`JSON_MODE_ADDENDUM` gains a compact variant list:
`wait{ms} | left_click{target} | right_click{target} | double_click
| move | drag | scroll | key{key,modifiers?} | type{text} | annotate
| pointer_emphasis | clear_annotations | ask_user{question} |
screenshot | cursor_position | done{summary?}` plus the target
shape note (ax selector OR point display_id+x+y).

Pro: zero new machinery — GUIDE_MODE_ADDENDUM already proves the
inline-enumeration pattern; model sees exactly what's valid.
Con: hand-maintained list (must be kept in sync with Action).

## Option B — embed the JSON schema document

Send the `actions` JSON-schema text verbatim. Con: huge, noisy —
LLMs do better with a compact enumeration than a schema dump.

## Option C — keep tools schema and send it anyway

`tools` in JsonPrompt mode — contradicts the mode (the endpoint
can't honor tool_calls); the schema would be there but never
callable — confusing. Rejected.

## Sync risk for A

Generate the enumeration from the Action enum? serde can't emit a
friendly list; a `const VARIANT_LIST: &str` next to Action (with a
test asserting every variant name appears) keeps it honest.
