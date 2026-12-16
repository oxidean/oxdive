# WI-0024 discovery — halt chord during blocking stdin review

## The gap (two-layered)

**Layer 1 — no select during review.** `self.ui.review(req).await`
(session.rs:511 batch path, :663 permission path) runs OUTSIDE the
main `tokio::select!` loop (:357) where `InputEvent::Chord(1)` is
handled. While any review is parked, the Esc×2 halt chord sits
unread in `input_events`. This hits EVERY sink — the bar's parked
oneshot (`bar/sink.rs:52`) has the same blind spot, not just console.

**Layer 2 — console review isn't even poll-able.**
`ConsoleSink::review`/`ask` call `std::io::stdin().read_line()`
synchronously INSIDE the async fn (session.rs:139,148). Even wrapped
in `select!`, the future blocks the whole task during poll — the
input arm never gets polled. Any select fix requires the stdin read
to become `spawn_blocking` so the future is cancellable.

## Event-loss hazard

A select that polls `next_input` consumes events. `Activity` /
`Chord(0)` arriving mid-review would be eaten — they must be stashed
(`VecDeque<InputEvent>`) and replayed at the next main-select
iteration. `next_input` (:725) is a free fn over the Option<Receiver>;
a stash field on SessionLoop + stash-first ordering in the main arm.

## Halt outcome — what "halt during review" means

The review future is abandoned mid-answer. For console this leaks a
`spawn_blocking` thread parked on `stdin().lock()` — acceptable ONLY
because halt ends the session (process proceeds to exit; at most one
leak per process, and no later stdin read can starve behind it since
no later read occurs). The bar case is clean — an unresolved oneshot
just drops.

The halt body already exists (main arm :358-363): warn, session
cancel, `gate.halt()`, status Done, return Done. The review-site
halt shares it — a denied review is NOT the same as halt (deny leaves
the gate alive; halt is terminal).

## Surfaces

- `UiSink::review`/`ask` signatures — unchanged (helpers wrap calls,
  not the trait).
- `SessionLoop` fields: + `event_stash: VecDeque<InputEvent>`.
- The select arm's `next_input` call becomes stash-aware (a method,
  not the free fn).
- `ConsoleSink::review`/`ask` → `spawn_blocking` internals.
- `on_permission`'s review site + the batch review site both wrap.
- `ui.ask` — same hazard; same wrapper applies (returns
  `Option<String>` — None = halted).

## Tests available

SessionLoop is generic over `C: Computer, O: Overlay, U: UiSink` and
input channels are injected mpsc receivers (see tests at :968+ —
`tx.send(InputEvent::Chord(1))` already drives the main arm). A test
UiSink whose review parks forever + a Chord(1) send → assert session
returns Done. ConsoleSink stdin internals: not unit-testable without
a pty — spawn_blocking shape verified by review.
