# Decision: mid-run steering transport + semantics

Status: accepted 2026-12-15 (WI-0010 brainstorming).
Analysis: `work/active/WI-0010-*/artifacts/brainstorm-steer-transport.md`,
`brainstorm-steer-visibility.md`.

## Decision

User text reaches a live `SessionLoop` through a dedicated text
channel, not the substrate event enum:

```rust
pub struct SessionInput {
    /// Substrate proxy (chords/activity) — bar forwards from its leg.
    pub events: Option<mpsc::Receiver<InputEvent>>,
    /// Steer/answer text from the UI — bar prompt submits land here.
    pub texts: Option<mpsc::Receiver<String>>,
}
```

`run_session_with_sink(..., input: SessionInput)` replaces the bare
`Option<mpsc::Receiver<InputEvent>>` param; `SessionLoop::new` gains a
`texts` arm in its `select!` → `session.steer(text)`.

Steering semantics (SkyDive parity):

- **Steer is always live** — while thinking, acting, paused
  (takeover), or held under gate review. The safety gate gates
  *actions*, never provider-visible context.
- **FIFO, bounded** — bar `try_send`s; a full queue warns
  ("steer queue full"), never blocks the UI.
- **Echo**: the bar renders `> text` locally on submit; provider-side
  re-echo is tolerated (it shows the agent received the steer).

## Rationale

- `InputEvent` stays substrate-honest — a `Text` variant would force a
  UI-domain case through the activity-suppression logic and every leg.
- The bar already builds `proxy_tx/proxy_rx` — retyping that pair to
  `String` preserves the plumbing while fixing the type.

## Rejected

- **`InputEvent::Text(String)`** — overloads the substrate enum; a
  synthesized `Text` can't come from a substrate leg anyway, so it would
  silently bypass suppression.
- **Echo-after-Ok** — feels laggy; failures already surface as warns.
- **Steer queueing behind review decisions** — contradicts
  steer-is-always-live; the provider should see user intent even while
  an action waits for approval.

## Risks

- `run_session_with_sink` signature churn — bounded (two callers).
- Provider echo duplication — accepted.
