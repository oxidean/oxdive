# WI-0024 spec — halt chord during blocking stdin review

## Contract

### `SessionLoop`
- New field `event_stash: VecDeque<InputEvent>` (default empty).
- `self.next_input()` (method, stash-first then channel — replaces
  the free `next_input(&mut self.input_events)` call at the main
  select arm).
- `async fn review_or_halt(&mut self, req: &ReviewRequest)
  -> Result<bool, ReviewHalt>` — select { input arm (biased first):
  Chord(1)→Err(ReviewHalt), other→stash+loop; review arm → Ok(bool) }.
- `async fn ask_or_halt(&mut self, q: &str) -> Result<String,
  ReviewHalt>` — same shape for `ui.ask`.
- Both review call sites (batch path, `on_permission`) and the
  `ask` call sites wrap; `Err(ReviewHalt)` runs the identical halt
  body as the main Chord(1) arm (warn, cancel, gate.halt, Done).
- `ReviewHalt` is a private marker type — no public surface.

### `ConsoleSink`
- `review`/`ask` bodies: the stdin `read_line` inside
  `tokio::task::spawn_blocking` — futures become poll-preemptible.
- Canceled read = detached thread parked on `stdin().lock()` —
  bounded one-per-process (halt ends the session); documented in
  `halt-during-review` ADR. Answer parsing unchanged.

## Non-goals
- No `UiSink` trait change, no `InputEvent` variants, no bar-state
  changes (bar benefits via the same wrapper for free).

## Acceptance criteria
1. [VERIFIED] A parked review + `Chord(1)` ⇒ session returns `Done` —
   hermetic (test UiSink parks review forever; drive Chord(1) via
   the injected `input_events` channel, same as :968 tests).
2. [VERIFIED] Non-halt events arriving mid-review replay afterwards (Activity
   stashes; post-review select still observes it) — hermetic.
3. [VERIFIED] `Err(ReviewHalt)` runs the real halt body: `gate.halted()` is
   observable post-run — hermetic via test.
4. [VERIFIED] Console read is spawn_blocking (code-reviewable; no pty test).
5. [VERIFIED] `ask` wraps identically — `ui.ask` callers get `Err` on chord.
6. [VERIFIED] Full gates: `cargo test`, clippy `-D warnings`, fmt, deny.

## Files
- `crates/oxdive/src/session.rs` — stash, method, helpers, call-site
  wraps, `ConsoleSink` spawn_blocking, `ReviewHalt` marker, tests.
