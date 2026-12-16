# ADR — unknown-identity grant semantics

## Status
Accepted — WI-0023 brainstorm B.

## Decision
When `focused_app()` is `None`: `decide_for(action, "*")` — existing
`*` grants may match. `approve` under unknown focus records NO grant;
the reviewed action executes once via `run_approved`, and the next
consequential action re-prompts.

## Consequences
- No `"*"` grant can ever be minted — unknown-focus approval is
  single-use, strictly safer than today's global `"desktop"` bucket.
- Gate's `approve()` signature stays; the loop simply skips the
  call when identity is unknown.
- Review UX can display "unknown application" honestly.

## Note — sampling instant
Identity is sampled when the held batch is processed (prompt time),
not when the user clicks approve. If the user switches focus
mid-review the grant lands on the app focused at prompt time — the
conservative direction (grant may be narrower than intended, never
broader).
