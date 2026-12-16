# Decision: bar session-view interaction — parked-oneshot UiSink

Status: accepted 2026-12-15 (WI-0004 specification).

## Decision

- **`BarUiSink: UiSink`** — a bounded-channel sender (`async_channel`,
  same cap/drop-oldest shape as `GpuiOverlay`) to the bar entity.
  `chunk`/`status`/`warn` are fire-and-forget `UiOp`s.
- **`review`/`ask` park a `oneshot`**: the sink sends `UiOp::Review`
  /`UiOp::Ask` with a `oneshot::Sender`; the bar renders an inline
  card (Approve/Reject buttons; the prompt row doubles as the `ask`
  input) and resolves it. Session thread never blocks on UI; channel
  closed → `review`→`false`, `ask`→`""` (safe defaults).
- **`BarState` pure model** — `mode: Idle|Running`, capped transcript
  (~500 lines, drop-oldest), `status`, `pending` card. All ops
  hermetic-testable like `OverlayScene`.
- **Manual pause deferred** — pause stays takeover-driven; a pause
  button injecting `Activity` would fight quiet-time auto-resume.
  Steering polish lands in WI-0010.

## Rationale

- Same async→GPUI bridge shape as the overlay (proven pattern, same
  drop-oldest guarantee — the SessionLoop never parks on a full UI).
- oneshot parking keeps `UiSink`'s async signature honest: review/ask
  are genuinely async user waits.
- Pure-model state keeps the whole interaction hermetically testable.

## Rejected

- Blocking modal dialogs — block the session's select-loop; inline
  cards preserve the Activity/quiet-time machinery.
- Unbounded transcript — a chatty provider would grow the vec without
  bound; capped deque matches the overlay's backpressure stance.
- Manual pause via synthetic `Activity` — auto-resume timer makes it a
  broken half-feature; out of scope.

## Risks

- `ask` answers typed into the prompt row could collide with a pending
  prompt submit — resolved by `pending` state (submit routes to the
  oneshot while a card is live).
