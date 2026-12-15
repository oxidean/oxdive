# Brainstorm: Provider + Computer trait shape

## Provider SPI

**A: session-oriented event stream (recommended)**
```rust
trait Provider {
    async fn start(&self, cfg: SessionCfg) -> Result<Box<dyn Session>>;
}
trait Session {
    async fn prompt(&self, prompt: Prompt) -> Result<()>;
    async fn steer(&self, text: String) -> Result<()>;   // mid-run redirect
    async fn cancel(&self) -> Result<()>;
    fn events(&self) -> EventStream;  // chunk | action_batch | permission | status | done
}
```
+ One shape fits all four transports: compat loop maps tool_call→
  action_batch; ACP maps session/update→events + session/request_permission
  →permission; Devin REST polls → synthesizes events; gui-model parse →
  action_batch. Steering/cancel are first-class because SkyDive parity
  demands mid-run redirect.
− Async-trait + boxed streams = trait-object ceremony; fakes must model
  ordering.

**B: request/response `complete(prompt) -> Reply`** — steering impossible,
cancel bolted-on; ACP doesn't fit; rejected.

**C: callback/channel-per-provider** — same semantics as A with worse
ergonomics and no uniform backpressure; rejected.

Recommendation: **A**. Event taxonomy lands in the schema crate so
providers and the session UI consume the same type.

## Computer trait

**D: `observe() -> Observation` + `act(&ActionBatch) -> Vec<Outcome>` (recommended)**
- `Observation { frame: Option<Frame>, ax: Option<AxTree>, displays: Vec<DisplayInfo> }`
  — frame optional because AX-only observation is the cheap path.
- `act` takes the batch (speculative unit) and returns per-action outcomes
  including an optional post-action frame diff (HCU token-saver pattern).
- `capabilities() -> ComputerCaps` — reports what this backend supports
  (capture, input kinds, AX, overlay, hotkey) so the session degrades
  honestly on Wayland.
**E: fine-grained** (`click()`, `type_()`…) — every call a round-trip;
contradicts batch execution; rejected.
**F: Act-only** with a separate Observer trait — splits one hardware
reality into two objects; the backends share connections (X11/portal);
rejected.

Recommendation: **D**, plus `capabilities()` — Wayland's partial-support
story needs it.

## Fake computer

`FakeComputer` in `oxdive-core`: scripted `Observation` queue + act journal
(records every Action, returns scripted outcomes), plus a `Consequences`
knob to test the gate. It is the test seam for executor, provider-loop,
and later WI-5 gate tests — belongs in core, not `#[cfg(test)]`, so
`oxdive-provider`'s own tests and external consumers can use it. Put it
behind a `test-support` feature so it never ships in release builds.

## Open questions for specify

- Backpressure: unbounded event channel + drop policy on frames, or
  bounded with coalescing? Lean bounded.
- Does `Session::events` return `impl Stream` or an `mpsc::Receiver`?
  Receiver = object-safe, simpler fakes.
- Permission event payload: does it carry the `Action` under review or a
  permission-id? Carry the action — the gate UI needs to show it.
