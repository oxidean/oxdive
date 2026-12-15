# Decision: delegated-session polling + event synthesis

Status: accepted 2026-12-15 (WI-0009 brainstorming).
Analysis: `work/active/WI-0009-*/artifacts/brainstorm-poll-events.md`.

## Decision

Devin Cloud is poll-only — the adapter turns
`GET …/sessions/{id}/messages` into a bounded `Event` stream.

**Cadence:** fixed interval **2s ± 25% jitter**, overridable via
`extra["poll_ms"]` (tests inject ~10ms). The poll task is a
`tokio::select!` on `interval` vs a oneshot shutdown written by
`cancel()`/drop — same pattern as `CompatSession`'s round task.

**Synthesis:** cursor-diff on the message list — track the last-seen
message id (count fallback when ids are absent); each poll emits one
`Event::Chunk` per new message and maps the session `status` field:

- `working`/`running` → `Status(Acting)`
- `suspended`/`blocked` → `Status(Paused)`
- `finished`/`expired` → `Done{summary}` (poll stops)
- `error`/`failed`/`killed` → `Error`
- unknown → `Status(Thinking)` + the raw status as a Chunk
  (forward-compatible)

`Done`/`Error` are emitted exactly once, then the task exits.

**Backpressure:** bounded `mpsc` (256); the cursor only advances on
successful sends — a full channel pauses the poll, never drops.

**`structured_output_schema`: deferred.** Text messages carry the result
for WI-9; a typed result channel is a possible follow-up if richer
completion reporting is wanted — recorded here so it isn't relitigated.

## Rationale

- Predictable beats clever: a fixed interval has one knob and no
  idle-detection state machine; Devin's UX is task-minutes-scale, so
  2s freshness is ample and API-polite.
- Cursor-diff over full-replay keeps transcript dedupe out of the bar.

## Rejected

- **Idle exponential backoff (1s→8s)** — variable status latency in the
  bar for marginal API savings; revisit if rate limits appear.
- **Full-replay each poll** — spams the transcript, pushes dedupe into
  the UI for no gain.

## Risks

- If Devin rewrites early messages (edits, collapses), a count-cursor
  could skip — mitigated by id-keying when the payload exposes ids.
- Poll latency means `Paused` surfaces ~2s late — acceptable for
  delegation UX; documented in the spec.
