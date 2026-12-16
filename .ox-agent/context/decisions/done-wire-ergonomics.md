# Decision: the wire accepts a bare `done` — `summary` serde-defaults

Status: accepted 2026-12-16 (WI-0020 brainstorming).

## Decision

`Action::Done.summary` gains `#[serde(default)]` — the Action type
keeps `summary: String` (required-shape domain contract) while the
wire accepts its absence. A bare `{"action":"done"}` deserializes
to `summary:""`, which downstream shows as-is or as "done".

## Why

- A bare `done` cost 2 corrective turns live (WI-0017 run) — a
  JsonPrompt model's reasonable minimal answer must not fail.
- The default lands at the single point ALL JSON paths share
  (Action's serde), covering `tools.rs` `de()` and
  `extract_json_actions` alike — no per-path patching.
- `DoneToolArgs.summary` gains the same `#[serde(default)]` for
  the tool-call path.

## Rejected

- `Option<String>` summary: changes the canonical type for every
  consumer — the domain contract stays `String`; only the wire
  tolerates absence.
