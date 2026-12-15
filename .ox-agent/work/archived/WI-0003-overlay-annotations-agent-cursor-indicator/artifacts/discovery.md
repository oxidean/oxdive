# Discovery — WI-0003 overlay annotations + agent cursor indicator

## Intent (PLAN.md WI-3)

SkyDive parity: draw visual annotations on screen (arrows/circles/freehand/text),
a visible "agent cursor" indicator at the point of action, click-through so the
user never loses control, Esc×2 already stops the loop (WI-5). Overlay ops are
already first-class actions: `Annotate`/`ClearAnnotations`/`PointerEmphasis`
route through `Executor` → `Overlay` trait (`oxdive-core/src/overlay.rs`) —
the WI fills the real impl, not the contract.

## Current state

- `Overlay` trait shipped: `annotate(AnnotateArgs)` / `clear()` /
  `emphasize(Target)` — fire-and-forget `Result<()>`. `NullOverlay` no-ops
  today; `FakeOverlay` is the test seam (`test-support`).
- `AnnotateArgs { kind: Arrow|Circle|Draw|Text, target: Target, ttl_ms, text }`
  — shapes fixed by schema; `Target::Point` is display-relative,
  `Target::Ax` resolves to bounds → the overlay receives resolved geometry.
- `SessionLoop` (tokio thread) owns `overlay: O: Overlay`; `Executor` routes
  annotate ops to it interleaved with computer ops (segmented dispatch, WI-5).
- `ui/mod.rs` has a GPUI placeholder window (`OxDiveBar`) — the WI-4 home;
  WI-3 needs its own window kind in the same GPUI app.
- `substrate::detect()` classifies X11 / Wayland-wlroots / Wayland-portal.

## Platform facts (verified — see research/gpui-overlay-mechanics.md)

- **Wayland**: `WindowKind::LayerShell` + `Layer::Overlay` + all-anchors +
  `KeyboardInteractivity::None` + `set_input_region(Some(&[]))` = native
  always-on-top transparent click-through. Complete.
- **X11**: `WindowKind::PopUp` → `override_redirect` (topmost, undecorated,
  transparent) + XShape empty input region via `x11rb` on the XID from
  `Window::window_handle()` (`HasWindowHandle` impl'd). Complete with one
  manual XFixes call.
- **Async→GPUI bridge**: `App` is main-thread only; `Overlay` impl = channel
  sender; GPUI entity drains via `cx.spawn`. Trait is already fire-and-forget.
- **Coordinates**: translate global logical px → per-window via `Monitor`
  bounds (xcap) + `scale_factor()` — same math as input legs; share helper.

## Decision queue → brainstorm

1. **One window vs per-display windows** — overlay per `Monitor` (correct
   per-display scale/bounds) vs single window spanning the union (simpler,
   wrong on mixed-DPI). Lean: per-display.
2. **Agent cursor: real-pointer-follow vs virtual cursor** — enigo moves the
   real cursor; SkyDive shows a distinct agent cursor. Options: (a) indicator
   ring drawn at action point + optional follow of real pointer via rdev
   mouse-move events (already listened for InputEvents); (b) purely virtual
   cursor rendered by overlay that animates to action points while the real
   cursor also moves (SkyDive-like decoupling). (a) is honest — the real
   pointer IS the agent's.
3. **Bridge architecture** — smol/mpsc channel + `cx.spawn` drainer vs
   per-frame poll. Lean: channel (event-driven, no busy poll).
4. **Annotation lifecycle** — TTL sweep inside GPUI entity (a `ttl_ms`
   registry + frame-tick expiry) vs explicit `clear()` only; spec'd TTL must
   actually expire.
5. **Overlay ops persistence model** — `annotate` appends to a scene list;
   `clear` empties; `emphasize` = transient pulse. Where state lives:
   the entity owns an `Annotations` model; Overlay handle never sees GPUI types.
6. **Caps reporting** — `caps.overlay` today reflects leg presence; overlay
   is UI-side, not substrate-side — `SessionLoop`/probe should report overlay
   availability separately (e.g. `Overlay` impl exposes `available()`) vs
   keep silently working (NullOverlay on headless `--run` without display).
   Decision needed: `run` in headless env keeps NullOverlay with a logged
   downgrade vs hard-fail.

## Acceptance shape (for specify)

- `GpuiOverlay` implements `Overlay` by enqueuing ops; entity renders all
  four `AnnotateKind` shapes + text at resolved coords on every display.
- Click-through verified: overlay presents but pointer events reach apps
  below (Wayland: empty input region; X11: XShape).
- TTL expiry honored; `clear()` empties; `emphasize` pulses without
  persisting.
- Real pointer gets a visible agent indicator during actuation.
- Hermetic tests: scene-model logic (add/expire/clear/translate) unit-tested
  headless; display-gated test for window+click-through under Wayland AND X11
  (xvfb can't prove transparency — mark what's verifiable).
- `--run` without display → `NullOverlay` + logged downgrade (no crash).
