# Option analysis — steer transport shape

How user text reaches a live `SessionLoop`.

## Option A — `SessionInput` struct on `run_session_with_sink` (RECOMMENDED)

```rust
pub struct SessionInput {
    pub events: Option<mpsc::Receiver<InputEvent>>,  // substrate proxy
    pub texts:  Option<mpsc::Receiver<String>>,      // steer/ask text
}
```

`SessionLoop` gains a `texts` field; the `select!` adds an arm:
`Some(text) => self.session.steer(text)`.

- ✅ Type-honest: `InputEvent` stays substrate-only (Chord/Activity);
  text is a different domain.
- ✅ The existing `proxy_rx` in shell.rs gets *retyped* to
  `mpsc<String>` — the plumbing shape survives, the enum doesn't grow
  a UI-flavored variant.
- ✅ Clean ask-answer path later (bar's review cards could reuse the
  same text channel).
- ❌ Signature churn: `run_session_with_sink` param + `SessionLoop::new`
  + test harness — bounded, mechanical.

## Option B — `InputEvent::Text(String)` variant

Reuses the existing channel end-to-end.
- ❌ `InputEvent` is the substrate enum (`Chord`/`Activity`) — a `Text`
  variant makes substrate legs responsible for a UI-domain event, and
  the activity-suppression logic gains a nonsensical case (a synthesized
  `Text` event can't come from the substrate anyway, so it'd bypass
  suppression silently).
- ❌ AtspiInputEvents / portal legs now carry a dead variant.

## Option C — shared `VecDeque` + notify

`Arc<Mutex<VecDeque<String>>> + Notify` — poller arm.
- ❌ Reimplements a channel worse; no backpressure.

## Steer semantics (same under any transport)

- FIFO through the bounded channel (64) — try_send at the bar;
  full → UI warn "steer queue full" (never blocks the UI).
- Steer-while-held (batch under review): the steer POSTs immediately —
  provider sees it while the gate blocks actuation. SkyDive parity:
  steering is always live; the gate only gates *actions*.
- Steer-while-paused (takeover): allowed — steer is provider-visible
  context, actuation stays paused.

## Recommendation

Option A. One signature churn, honest types, reuses the plumbed channel
shape.
