# WI-0029 discovery — post-actuation result visibility before Done

## Two terminal sites, both drop results silently

- `Event::Done` (session.rs:367): chunks summary + status Done;
  `pending_results` (undelivered TurnResults) discarded.
- `Action::Done` in-batch (:616): `acc.parts` (per-action rows:
  "#0: ok", "#1: failed — no such window") + `acc.data` dropped
  entirely — never built into a TurnResult, never surfaced to the UI.
  The `parts.is_empty()` flush at :622 sits AFTER the early return.

The user sees `[done]` + summary but never which actuations landed.
Per-action failure rows in the terminal batch are invisible.

## Provider-side is intentionally out of scope

The results channel pairs TurnResults to the provider's pending tool
calls — post-Done there IS no next turn; prompting a settling session
risks re-driving it. Visibility = user-facing (`ui.chunk`), not a
wire change.

## Surfaces

- `session.rs:367` and `:616` — flush pending results' summaries +
  the terminal batch's rows via `ui.chunk` before `status(Done)`.
- `TurnResult.summary` is `parts.join(", ")` — the rows already
  exist in the right form; `acc.data` counts perception payloads
  (surfaced as a count note — payloads are provider-bound data, not
  user text).
- `UiSink` unchanged; ConsoleSink gets the lines free; bar sink's
  `chunk` lands in transcript.
