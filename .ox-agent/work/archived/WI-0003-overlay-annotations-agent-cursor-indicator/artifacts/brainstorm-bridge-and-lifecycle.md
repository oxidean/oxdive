# Brainstorm — async→GPUI bridge + annotation lifecycle

## Questions
(1) How do Overlay ops cross from the tokio SessionLoop to the main-thread
GPUI App? (2) How do annotations live, expire (ttl_ms), and clear?

## Bridge options

### A. Channel + cx.spawn drainer (recommended)
- `GpuiOverlay` clones an `async_channel::Sender` (or smol `mpsc`). The GPUI
  app, at startup, `cx.spawn`s a task `loop { rx.recv().await; cx.update(|cx|
  entity.update(op)) }`. `annotate()` = `try_send`, return `Ok`.
- Pros: event-driven (zero busy polling); GPUI-native (`cx.spawn` exists for
  this); op ordering preserved by channel order; testable — the model can be
  exercised headless by feeding the same op enum.
- Cons: channel depth policy needed — `try_send` with bounded cap + drop-
  oldest on `ClearAnnotations` superseding, or unbounded (op rate is low:
  annotations are per-action, ~1/s max — unbounded acceptable, bounded safer).

### B. Per-frame polling
- Entity drains a `Vec<Op>` under `Mutex` every frame.
- Pros: no channel dep.
- Cons: polls when idle; latency jitter to frame boundary; uglier.

### C. Direct `App` calls from tokio thread
- Not possible: `App` is not Send; would need unsafe plumbing. Rejected.

## Lifecycle options

### A. Scene-model entity (recommended)
- `OverlayScene` entity owns `Vec<Annotation {id, kind, geometry, created_at,
  ttl_ms, text}>` + `emphasis: Option<{target, started_at}>`. Ops:
  `Add`/`Clear`/`Emphasize`. A `cx.spawn` ticker (or render-time check)
  sweeps expired TTLs. `clear()` = empty vec. `emphasize` = transient pulse
  (~800ms, fixed duration, doesn't persist).
- Pros: pure-data model → hermetic unit tests for add/expire/clear/translate
  without a window; render is a projection of the model.

### B. Fire-and-forget draws
- Each op immediately draws; expiry via per-op timers.
- Cons: no inspectable state; can't test; TTL edge cases multiply.

## Recommendation
A + A: bounded channel → `cx.spawn` drainer → `OverlayScene` model; TTL swept
in model logic (testable), not per-op timers. Drop policy: bounded cap 256,
drop-oldest with a logged warn (never block the SessionLoop).
