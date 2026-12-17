---
covers:
  - crates/oxkite/src/ui/**
  - crates/oxkite/src/main.rs
  - crates/oxkite/Cargo.toml
  - Cargo.toml
---

# WI-0003 spec — overlay annotations + agent cursor indicator

Governing ADRs: `context/decisions/{overlay-window-topology,
agent-cursor-indicator,overlay-bridge,overlay-availability}.md`
Mechanics reference: `context/research/gpui-overlay-mechanics.md`

## Intent

Implement the `Overlay` trait on a real GPUI surface: per-display
transparent always-on-top click-through windows rendering `Annotate`
shapes, an agent-active cursor indicator, TTL lifecycle, and graceful
headless degradation — so providers' overlay ops become visible to users.

## Scope

In scope: `ui/overlay/` module (scene model, GPUI entities, per-OS window
strategy), `GpuiOverlay` handle implementing `Overlay`, `run` wiring +
display probe, hermetic scene-model tests, display-gated window tests.
Out of scope: bar UI (WI-4), guide mode (WI-7), Windows/macOS overlay
windows (WI-11/14 reuse the scene model), provider changes.

## Contracts

1. **`GpuiOverlay: Overlay`** — cloneable handle over a bounded
   `async_channel` (cap 256, drop-oldest + warn). `annotate`/`clear`/
   `emphasize` enqueue `OverlayOp` and return `Ok` on send, `Err` only if
   the channel is closed (app exited). Never blocks the SessionLoop.
   `available() -> bool` reports whether a real overlay is live.
2. **`OverlayScene` (pure model, no gpui types)** —
   `annotations: Vec<Annotation>`; `Annotation { kind: AnnotateKind,
   points: Vec<(f32,f32)> /* global physical px */, text: Option<String>,
   created: Instant, ttl: Option<Duration>, display_id: u32 }`;
   `emphasis: Option<Emphasis>` (transient, ~800ms); `indicator:
   Option<Indicator>`. Ops: `add`, `clear`, `apply(op)`, `sweep(now)`
   (drops expired TTLs + finished emphasis), `has_expirable(now)` (lets
   the ticker skip no-op notifies). Anchoring: `Point{display_id:0}` =
   global px resolved by display-bounds containment, `display_id>0` =
   display-relative; `Ax` needs `bounds_hint` else degrades to drop.
   `to_window_local(global, monitor, scale)` projects global →
   window-local px per window.
3. **Window strategy** — `OverlayBackend::{LayerShell|X11PopUp}` chosen by
   `substrate::detect()` session class (reuses the probe, no env sniff):
   - Wayland → `WindowKind::LayerShell{layer:Overlay,
     anchor:TOP|BOTTOM|LEFT|RIGHT, exclusive_zone:None,
     keyboard_interactivity:None}` + `set_input_region(Some(&[]))`.
   - X11 → `WindowKind::PopUp` + `Transparent` + `focus:false` +
     `is_movable:false` + XShape empty input region via `x11rb` on the
     XID from `window_handle()` (xcb `xfixes`/`shape` ext).
   Per-display windows; scene projects per window.
4. **Agent cursor indicator** — ring/badge element at the actuation
   target while actuation is in flight (op type `Indicator{at,active}` or
   derived from `emphasize`/`annotate` targets + session-actuating state
   forwarded by SessionLoop). Follows the real pointer per
   `agent-cursor-indicator.md` — no virtual cursor.
5. **Rendering** — one GPUI view per display drawing the scene
   projection: `Pointer` (line+head), `Circle` (ring bbox), `Draw`
   (polyline; `AnnotateArgs` carries no waypoints today so a caret marks
   the anchor — degrade, never no-op), `Text` (label + caret). Colors/
   styles fixed constants (visible on light+dark).
6. **Headless degrade** — `run` probes display usability (display env +
   window-open success); failure → `NullOverlay` + one warn log +
   `overlay:false` in session status. Never gates the task.
7. **Wiring** — `main.rs run` launches GPUI app on the main thread and
   the SessionLoop on a spawned thread (documented ownership: UI main,
   loop tokio); `SessionLoop` gets `GpuiOverlay` when live, `NullOverlay`
   otherwise.

## Acceptance criteria

- [x] `GpuiOverlay` implements `Overlay`; ops land in `OverlayScene` via
  the channel (unit test: feed ops → model state asserts).
- [x] All four `AnnotateKind` shapes + text render into scene state;
  `clear()` empties; `emphasize` is transient and sweeps.
- [x] TTL expiry honored by `sweep`; no-ttl annotations persist until
  `clear`.
- [x] `translate` correct across monitor bounds incl. non-origin displays
  and scale factors (table-driven hermetic tests).
- [x] Click-through: Wayland `set_input_region(Some(&[]))`; X11 XShape
  empty region applied — display-gated tests assert the call path (X11
  window accepts input-region application; Wayland asserts region set).
- [x] Agent indicator renders at actuation target while actuating.
- [x] `run` without display → `NullOverlay` + logged `overlay:false`, no
  crash, session proceeds.
- [x] Hermetic tests: ≥12 covering model ops, TTL sweep, translate,
  channel drop-oldest, indicator state, degrade path.
- [x] Display-gated tests registered under the env-gate convention
  (`substrate-testing` ADR) for both Wayland and X11 paths.
- [x] `cargo clippy -- -D warnings` clean on the touched crates; spec
  drift reconciled (`spec_impact` on outputs).
