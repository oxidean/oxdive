# Decision: async→GPUI bridge and annotation lifecycle

Status: accepted 2026-12-15 (WI-0003 brainstorm).

## Decision

- **Bridge**: `GpuiOverlay` implements `Overlay` as a bounded-channel
  sender (`async_channel`, cap 256, drop-oldest with a logged warn — the
  SessionLoop never blocks). The GPUI app `cx.spawn`s a drainer that
  applies ops to the `OverlayScene` entity. Channel order preserves op
  order.
- **Lifecycle**: `OverlayScene` owns
  `Vec<Annotation{id, kind, geometry, created_at, ttl_ms, text}>` plus a
  transient `emphasis` slot (~800ms pulse, never persists). `annotate`
  appends, `clear()` empties, `emphasize` sets the transient slot. TTL
  expiry is swept in model logic — pure data, hermetically testable,
  no per-op timers.

## Rationale

- `App` is main-thread-only and not Send; a channel is the GPUI-idiomatic
  crossing (`cx.spawn` can await channels).
- A pure-data scene model makes add/expire/clear/translate testable without
  a display — the window is just a projection.

## Rejected

- Per-frame poll — busy-polling when idle, latency to frame boundary.
- Direct `App` access from the tokio thread — impossible without unsafe.
- Fire-and-forget per-op timers — no inspectable state, can't test.

## Risks

- Drop-oldest on a full channel could lose annotations under a pathological
  provider; cap is sized far above real op rates (~1/s) and the drop is
  logged.
