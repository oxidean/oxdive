---
covers:
  - crates/oxdive/src/computer/**
  - crates/oxdive/Cargo.toml
  - .github/workflows/ci.yml
---

# WI-0002 spec — Linux computer substrate (X11 full, Wayland best-effort)

Governing ADRs: `context/decisions/{linux-backend-org,wayland-legs,
frame-diff,ax-resolution,os-strategy,crate-topology}.md`.
Governing spec of record: `context/specs/foundations-…` (Computer
contract — this WI implements it, does not change it).

## Scope — in

1. **`crates/oxdive/src/computer/`** — real module replacing the WI-1 stub:
   - `mod.rs` — `LinuxComputer` ctor + runtime session detection +
     per-leg trait-object composition (linux-backend-org ADR).
   - `linux/x11.rs` — xcap XCB capture (monitor+window), enigo x11rb
     input (XTest), rdev XRecord listen for global hotkey.
   - `linux/portal.rs` — ashpd 0.13 clients: `screencast`/`screenshot`
     via xcap's portal path for capture; own `remote_desktop` input and
     `global_shortcuts` hotkey clients (best-effort).
   - `linux/wayland_wlr.rs` — enigo `wayland`-feature input for wlroots.
   - `linux/atspi.rs` — atspi 0.30 tree walk, `GetExtents` resolution,
     per-call timeouts + app blacklist (axx lessons).
   - `linux/detect.rs` — session/compositor probe → leg selection.
   - `diff.rs` — bbox-diff over consecutive X11 frames.
   - `resolve.rs` — `Target` resolution: `Ax` → atspi walk →
     `bounds_hint` → typed error; `Point` → display-coords validation.
2. **Feature/dep adjustments** (bin `Cargo.toml`): `enigo` gains
   `wayland` feature; `ashpd` gains module features
   `["remote_desktop","global_shortcuts","screencast","screenshot",
   "pipewire","raw_handle"]` (runtime stays async-io via gpui — no
   `tokio`); `atspi` gains `proxies`. `wl-cast` stays declared, unused
   (documented fallback).
3. **Tests** — unit tests for detect/resolve/diff logic (no display
   needed); xvfb+dbus integration test(s) exercising capture+input+ax
   legs on X11; all real-display tests `#[ignore]`-gated behind
   `OXDIVE_TEST_DISPLAY` env so `cargo test` stays hermetic by default,
   with a CI job running them under xvfb.
4. **CI** — sysdep step gains `xvfb`, `dbus-x11`, `at-spi2-core`,
   `xdotool` (or equivalent test app); a `test-display` step runs the
   ignored tests under `dbus-run-session xvfb-run`.

## Scope — out

- Windows/macOS substrate (WI-0011/14). `cfg(target_os)` gates keep
  this module Linux-only.
- Overlay annotations, agent cursor (WI-0003) — the substrate exposes
  caps only.
- Consequential-review gating (WI-0005) — `act` executes what it
  receives; review is executor-side.
- wl-cast implementation (documented fallback only).
- XDamage/damage-region diffs (documented future optimization).

## Contracts

```rust
// crates/oxdive/src/computer/mod.rs (Linux build)
pub struct LinuxComputer { /* per-leg Option<Box<dyn ..>> legs */ }
impl LinuxComputer {
    /// Probe session, build available legs. Never panics on missing
    /// backend pieces — legs are Option; caps reflect what built.
    pub fn detect() -> Self;
}
#[async_trait] impl Computer for LinuxComputer { /* contract as WI-1 */ }
```

Leg traits (private to `computer`):

```rust
trait Capture { fn frame(&self, hint) -> Result<Option<Frame>>; }
trait Input   { fn act(&self, &Action) -> Result<()>; }
trait Hotkey  { fn listen(&self) -> mpsc::Receiver<HotkeyEvent>; }
trait Ax      { fn resolve(&self, &AxSelector) -> Result<Rect>;
                fn tree(&self) -> Result<AxTree>; }
```

Semantics:

- `act()` on pointer actions: resolve `Target` first (Ax → bounds_hint →
  Point → error), then dispatch to the input leg. No input leg → all
  actuating actions return `Error::Unsupported`.
- `observe(hint)` returns legs' results composed; absent legs →
  `None` fields, never error.
- Hotkey events stream via a side channel the bin wires in WI-4;
  substrate only exposes `listen()`.
- Errors use `oxdive_core::Error`; substrate-specific causes become
  `Error::Substrate { .. }` if a new variant is needed — prefer reusing
  existing variants.

## Acceptance criteria

- [ ] `cargo check`/`clippy -D warnings`/`fmt`/`deny`/`doc` green.
- [ ] `cargo test` hermetic-green (no display required) — unit tests for
  detect table, AxSelector matching, bbox-diff, KeyArgs→enigo mapping.
- [ ] `OXDIVE_TEST_DISPLAY=1 cargo test -- --ignored` passes under
  `dbus-run-session xvfb-run` (CI job proves it): capture returns a
  frame; synthetic input event lands (verified via xdotool/xev or an
  xcap-observed change); AT-SPI resolves a known test app's widget.
- [ ] `ComputerCaps` correct per session: full-true on X11; Wayland
  legs report true only for legs that constructed.
- [ ] Target::Ax resolves via AT-SPI on a GTK test app; falls back to
  `bounds_hint`; errors cleanly without a bus.
- [ ] Enigo `libei_*` features NOT enabled (lockfile shows no third
  ashpd); `ashpd` stays 0.13 `default-features=false` + listed modules.
- [ ] docs: `computer/` rustdoc describes the leg map + honest Wayland
  gaps; PLAN.md WI-2 box ticked at ship.
