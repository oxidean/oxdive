# ADR — halt chord delivery during UI-blocking calls

## Status
Accepted — WI-0024.

## Decision
SessionLoop gains `event_stash: VecDeque<InputEvent>` and a
stash-aware `next_input`; a `review_or_halt`-shaped select helper
wraps `ui.review`/`ui.ask` call sites (biased: input arm wins races).
`ConsoleSink::review`/`ask` read stdin inside `spawn_blocking` so the
futures are poll-preemptible. Chord(1) mid-review abandons the UI
future and runs the existing halt body.

## Consequences
- Non-halt InputEvents consumed during review stash + replay —
  nothing is eaten.
- Console abandon leaks one `spawn_blocking` thread parked on
  `stdin().lock()`, bounded-one-per-process because halt ends the
  session. Documented, no mitigation.
- Works identically for the bar sink (oneshot abandon is clean) —
  the blind spot was loop-level, not sink-level.
