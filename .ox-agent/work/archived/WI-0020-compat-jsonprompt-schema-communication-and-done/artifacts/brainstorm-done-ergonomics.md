# Brainstorm — done ergonomics

## Option A — Option<String> at the Action level (rejected)

`Action::Done{ summary: Option<String> }` changes the canonical
contract for every consumer — the Action is core wire shape; a
"done" without a story is the provider's gap, not the domain's.

## Option B — tolerant parse at the compat seam (recommended)

`DoneToolArgs.summary` → `Option<String>` (or `#[serde(default)]`)
at tools.rs's parse path; a bare `done` deserializes with a default
("done"). The Action wire contract is untouched — the adapter fills
the gap the narrow model leaves.

## Consistency check

`extract_json_actions` parses the SAME Action shape — if Done's
summary is required at the Action level, bare done in the JSON array
fails there too. So the default must live where the JSON is parsed:
tools.rs's `de::<DoneToolArgs>` AND/OR Action's serde default on
`summary`. Cleanest single point: `Action::Done.summary` gets
`#[serde(default)]` + `String` stays — the domain variant keeps a
required-shape type but the WIRE accepts its absence.
