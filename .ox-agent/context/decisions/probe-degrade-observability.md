# Decision: degrade reason rides the mode chunk

Status: accepted 2026-12-16 (WI-0017 brainstorming).

## Decision

The `mode:` announcement becomes reason-suffixed on degrade, e.g.
`mode: JsonPrompt (endpoint rejected tool_choice)` /
`mode: JsonPrompt (probe unreachable after retries)` /
`mode: JsonPrompt (model answered in prose)`. While the transient
ladder retries, a `mode: probing…` chunk makes the wait legible.

## Why

The smoke finding's core was invisibility — the session degraded and
only output quality hinted at it. The chunk is free text already
rendered by every sink, so observability costs one format call and
no Event taxonomy change.

## Consequence

`ProbeReason` variants map 1:1 to ladder exit points; tests assert on
the emitted chunk strings.
