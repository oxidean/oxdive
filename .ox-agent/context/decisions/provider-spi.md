# Decision: Provider SPI and Computer trait shapes

Status: accepted 2026-12-15 (WI-0001 brainstorming).
Analysis: `work/active/WI-0001-*/artifacts/brainstorm-provider-spi.md`.

## Decision

**Provider** is a session-oriented SPI in `oxdive-core`:

```rust
trait Provider {
    async fn start(&self, cfg: SessionCfg) -> Result<Box<dyn Session>>;
}
trait Session {
    async fn prompt(&self, prompt: Prompt) -> Result<()>;
    async fn steer(&self, text: String) -> Result<()>;
    async fn cancel(&self) -> Result<()>;
    fn take_events(&mut self) -> Option<mpsc::Receiver<Event>>;  // once-only handout
}
```

`Event` lives in core; `permission` events carry the `Action` under review
so the gate UI can render it. One SPI shape serves all four transports:
compat loop (tool_call → action_batch), ACP (session/update → events),
gui-model (parsed text → action_batch), Devin REST (poll → synthesized
events).

**Computer**:

```rust
trait Computer {
    async fn observe(&self, hint: ObserveHint) -> Result<Observation>;
    async fn act(&self, batch: &ActionBatch) -> Result<Vec<Outcome>>;
    fn capabilities(&self) -> ComputerCaps;
}
```

- `Observation { frame: Option<Frame>, ax: Option<AxTree>, displays }` —
  frame optional; AX-only observation is the cheap path.
- `act` takes the batch — speculative execution unit; per-action
  `Outcome` may carry a post-action frame diff (HCU token saver).
- `capabilities()` reports capture/input/AX/overlay/hotkey support so
  sessions degrade honestly (Wayland's partial story demands it).

**FakeComputer** ships in `oxdive-core` behind `test-support` feature:
scripted `Observation` queue + act journal + consequences knob — the test
seam for executor, gate, and provider-loop tests; never in release builds.

## Rationale

- SkyDive parity requires mid-run steering and cancel — request/response
  traits can't express it; the event stream can.
- `act(batch)` matches the provider's native emission unit and halves
  round-trips vs per-action calls.

Amended 2026-12-15 (WI-0006): `Prompt` gains `results:
Option<Vec<TurnResult>>` — the channel executed outcomes re-enter the
conversation through. See `results-channel.md`.
- `capabilities()` is the honest-degradation mechanism: Wayland will
  report partial support at runtime rather than fail mysteriously.

## Rejected alternatives

- `complete(prompt) -> Reply` request/response — can't steer/cancel; ACP
  doesn't fit.
- Split Observer/Actuator traits — backends share connections (X11 conn,
  portal session); splitting is artificial.
- Channel-per-provider callbacks — same semantics, worse ergonomics and
  no uniform backpressure.

## Risks accepted

- Async trait + boxed streams = trait-object ceremony; `async_trait` +
  `mpsc::Receiver` chosen over `impl Stream` for object safety and
  simpler fakes.
- Backpressure policy (bounded channel + frame coalescing) is a specify-
  stage detail, not yet decided.
