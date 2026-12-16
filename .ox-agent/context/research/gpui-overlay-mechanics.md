# GPUI overlay mechanics — verified against vendored sources (gpui 0.3.0 / gpui_platform_linux 0.3.0)

The overlay needs: always-on-top fullscreen transparent surface + click-through +
selective interactivity + per-display windows + a bridge from the async SessionLoop
to the GPUI main thread. All verified in the vendored crate sources.

## Window capabilities (gpui/src/platform.rs)

- `WindowOptions.window_background = WindowBackgroundAppearance::Transparent` —
  plain alpha transparency (variants: Opaque/Transparent/Blurred/Mica*).
- `WindowOptions.display_id: Option<DisplayId>` — one overlay window per monitor.
- `WindowKind::LayerShell(LayerShellOptions)` — **Wayland only**
  (`#[cfg(all(target_os="linux", feature="wayland"))]`). `LayerShellOptions`:
  `layer: Layer::Overlay` (always-on-top layer), `anchor: TOP|BOTTOM|LEFT|RIGHT`
  (fullscreen stretch), `exclusive_zone: None` (no reserved space),
  `keyboard_interactivity: KeyboardInteractivity::None` (never steals focus),
  `margin`, `namespace`.
- `WindowKind::PopUp` — "appears above all other windows". On the X11 backend it
  sets `override_redirect=1` (x11/window.rs:518,620): unmanaged → topmost,
  undecorated, compositor-transparent. Still receives input.
- `PlatformWindow::set_input_region(Option<&[Bounds<Pixels>]>)` — Wayland impl
  (wayland/window.rs:2191) maps `None` → whole surface, `Some(&[rects])` →
  restricted input, `Some(&[])` → **full click-through** (empty wl_region).
  Selective rects = interactive islands inside a click-through surface.
- X11 has **no** `set_input_region` impl. Click-through needs XShape
  (XFixes `shape` ext) applied to the window's XID — obtainable because
  `gpui::Window` implements `raw_window_handle::HasWindowHandle` +
  `HasDisplayHandle` (window.rs:8607-8619). Doable out-of-band with `x11rb`/
  `xcb-shape`: set `ShapeInput` region to empty.

## Per-session overlay strategy (Linux-first)

- **Wayland**: `LayerShell` window, `Layer::Overlay`, all-anchors,
  `keyboard_interactivity: None`, `set_input_region(Some(&[]))` while
  annotate-only. If an interactive element ever lives on the overlay, expand
  the input region to just that rect — the bar (WI-4) should be its own
  LayerShell surface (`Layer::Top`) rather than eating clicks through the
  annotation layer.
- **X11**: `WindowKind::PopUp` + `window_background: Transparent` +
  `is_movable: false`, `focus: false` + XShape empty input region on the XID
  from `window_handle()`. Fallback without compositor alpha: still draws but
  on opaque bg — acceptable degradation, surface as caps flag.
- Session detection reuse: `substrate::detect()` already knows
  X11/Wayland-wlroots/Wayland-portal — overlay picks the backend by the same
  probe, not by re-sniffing env vars.

## Async → GPUI bridge

`SessionLoop` (tokio) calls `Overlay::annotate()`; the GPUI windows live on the
main thread's `App`. `App` is not Send. Bridge: `Overlay` impl = lightweight
handle cloning an `mpsc`/smol sender; the GPUI side drains it inside
`cx.spawn` (entities can await channels) or per-frame polling, translating ops
to entity updates. All `Overlay` methods return immediately after enqueue —
the trait is fire-and-forget anyway (`Result<()>` only for enqueue failure).

## Coordinate spaces

- `Target::Point` is display-relative (executor's `resolve_action` rewrites to
  global logical px before input legs; annotation targets stay as resolved
  target objects). The overlay must translate global → per-window coords using
  each `Monitor`'s bounds (xcap already exposes them) — same math the
  input legs do; keep a shared helper.
- Scale factor: GPUI reports per-window `scale_factor()`; xcap bounds are
  physical/logical depending on backend — verify mapping in a display-gated
  test, don't assume 1:1.

## Prior art inside gpui ecosystem

- Zed's own overlay surfaces (popovers/menus) use `AnchoredPopup`/`PopUp`;
  layer-shell support was added for Linux docks/notifications — exactly our
  case.
- `wl-cast` proves wlroots virtual input is separate concern — overlay is
  pure rendering, no input permissions needed.
