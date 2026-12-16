# Decision: gui-model session shape — sibling provider over compat transport

Status: accepted 2026-12-15 (WI-0013 brainstorming).
Analysis: `work/active/WI-0013-*/artifacts/brainstorm-architecture.md`,
`brainstorm-turn-cycle.md`.

## Decision

GUI-model support is a new `provider::gui_model` module selected by
`provider_id == "gui-model"` — it reuses compat's `wire`/`sse`
transport (OpenAI-compatible chat completions incl. `image_url`
parts) but owns its own session, history, and parser. It is NOT a
fourth mode inside `provider::compat`.

- History entries are text-form `Thought:`/`Action:` pairs, not
  `tool_calls` — the dialect has no tool channel; results go back as
  user text with synthetic ids `dsl-{n}`.
- `vision` is forced on: every user message carries the current frame
  (resized — see gui-model-dsl-coord-space).
- Error posture mirrors jsonprompt: one corrective retry on
  unparseable output, then `Event::Error`; `gui_model.max_steps`
  (default 50) bounds runaway turns; a repeat-action guard (same
  action+coords 3×) ends with Done.

## Why not a compat mode
Compat's session invariants are tool_call-shaped (call ids, tool
role, batched surfaces). A gui-model turn shares only the HTTP/SSE
glue; embedding it would deepen compat's mode arms for no reuse.
Sibling keeps compat untouched and the adapter removable.
