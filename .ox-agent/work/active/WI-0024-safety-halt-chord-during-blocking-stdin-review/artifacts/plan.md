# WI-0024 plan — halt chord during blocking stdin review

## S1 — session machinery (session.rs)
1. `event_stash: VecDeque<InputEvent>` field (init empty).
2. `ReviewHalt` private marker struct.
3. `async fn next_input_ev(&mut self)` — stash.pop_front() else
   `next_input(&mut self.input_events).await`. Replace the main
   select arm's `next_input(...)` call.
4. `review_or_halt(req)` / `ask_or_halt(q)` — biased select loop.
5. Wrap the batch-review site + `on_permission` + ask callers;
   `Err(ReviewHalt)` → halt body → return Done.

## S2 — ConsoleSink spawn_blocking
`review`/`ask` read stdin via `spawn_blocking(|| read_line)`.

## S3 — tests
- Parked review + Chord(1) → session Done + gate halted.
- Activity mid-review replays post-review (paused observable).
- Reuse the :968-style test harness (TestComputer + channels).

## S4 — gates
cargo test / clippy / fmt / deny.
