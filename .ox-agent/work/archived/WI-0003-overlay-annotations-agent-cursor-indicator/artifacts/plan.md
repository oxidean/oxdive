# Plan — WI-0003 overlay annotations + agent cursor indicator

Stages are dependency-ordered and individually testable. S1–S2 pure-model
(no display needed); S3–S5 GPUI wiring (display-gated tests); S6 gates.

## S1 — `OverlayScene` pure model + ops + translate
- `ui/overlay/scene.rs`: `Annotation`, `OverlayScene{add,clear,emphasize,
  sweep,translate}`, `OverlayOp` enum (`Annotate/ClearAll/Emphasize/
  Indicator`), display-local geometry storage.
- `translate(global_pt, monitor_bounds, scale)` — table-driven tests:
  origin display, non-origin display, 1.0/1.5/2.0 scale factors, clamping.
- Tests (≥8): add/clear/emphasize-transient, TTL sweep expiry, no-ttl
  persistence, translate table.
- Gate: `cargo test -p oxdive overlay::scene` green.

## S2 — `GpuiOverlay` channel handle + drop policy
- `async_channel` dep (bounded 256); `GpuiOverlay{tx}` implements
  `Overlay` → `try_send(OverlayOp)`; `available()`.
- Tests: ops land in rx; `available` reflects channel state; drop-oldest
  on a stuffed channel returns `Ok` + warn (not block); closed channel →
  `Err`.
- Gate: tests green; `NullOverlay` stays for headless.

## S3 — overlay windows: LayerShell (Wayland) + X11 PopUp + XShape
- `ui/overlay/window.rs`: `OverlayBackend` from `substrate::detect()`;
  per-`Monitor` window open at monitor bounds:
  - Wayland: `LayerShell{layer:Overlay, anchor:all, exclusive_zone:None,
    keyboard_interactivity:None}` + `set_input_region(Some(&[]))`.
  - X11: `WindowKind::PopUp` + `Transparent` + `focus:false`,
    `is_movable:false`; then `x11rb` `xfixes`/`shape` empty input region
    on the XID from `window_handle()`.
- Deps: `async-channel`, `x11rb` (`xfixes`/`shape` features).
- Display-gated tests (env-gate convention): window opens on each
  backend; input-region call path exercised (Wayland: region-set API;
  X11: shape call returns Ok on a real X display — xvfb in CI).
- Gate: `cargo check` clean; gated tests pass under their sessions.

## S4 — scene projection view + drainer + indicator
- `ui/overlay/view.rs`: per-window `Render` drawing the scene projection
  — Arrow(line+head)/Circle(ring)/Draw(polyline)/Text(label); agent
  indicator ring at `Indicator{at,active}` from ops (SessionLoop emits on
  actuation; `emphasize` also surfaces as the pulse).
- `cx.spawn` drainer: `rx.recv` → `cx.update` → scene op → per-window
  entities refresh.
- Tests: projection produces expected primitives per `AnnotateKind` +
  text; indicator state toggles; multi-display projection maps correct
  window.
- Gate: model/projection tests green.

## S5 — `run` wiring + degrade + probe
- `main.rs run`: probe display usability → live `GpuiOverlay` (GPUI app
  owns main thread; SessionLoop on spawned tokio thread — documented) or
  `NullOverlay` + warn + `overlay:false` status. `run_bar_placeholder`
  untouched (WI-4 home).
- Test: degrade path unit-testable via injected probe; headless `run`
  proceeds.
- Gate: `cargo run -- --help`/`run` smoke; headless degrade asserted.

## S6 — gates + closeout
- `cargo fmt --check`, `clippy -D warnings` (touched crates), `deny check`,
  `doc`, full `cargo test`, windows-target `check` (new code is
  linux-gated — ensure cfg keeps windows compile).
- `PLAN.md` WI-3 row ticked at ship.

## Known deviations/risks
- `async-channel` + `x11rb` are new deps (x11rb likely already in tree
  via enigo — check before adding).
- XShape click-through needs the xcb `xfixes`/`shape` request — keep it
  behind a small helper so the failure path degrades to input-receiving
  overlay rather than panic.
- Indicator binding to actuation needs SessionLoop to emit an `Indicator`
  op — small additive change in `session.rs` (in spec scope).
