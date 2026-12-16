# Reference: verified Rust Linux substrate crates

> Verified 2026-12-15 against vendored sources in `~/.cargo/registry` (xcap
> 0.10.1, enigo 0.6.1, rdev 0.5.3, atspi 0.30.0, wl-cast 0.2.3, ashpd
> 0.13.13/0.14.3). Companion to `substrate.md` (OS primitives, language-
> agnostic) and `standards/tech-stack.md` (what we selected).

## Backend surfaces (vendored source facts)

### xcap 0.10.1 — capture

- `src/linux/`: `xorg_capture.rs` (xcb), `wayland_capture.rs`,
  `impl_monitor.rs`, `impl_window.rs`, video recorder impls.
- Wayland capture uses `ashpd` ScreenCast/Screenshot + `pipewire` — both
  unconditionally compiled on Linux (no opt-out feature).
- Linux deps: `xcb`, `pipewire`, `ashpd` (see version splat below).
- API: `Monitor::all()`/`Window::all()` → `capture_image()` → `RgbaImage`.

### enigo 0.6.1 — input

- `src/linux/`: `x11rb.rs` (default), `xdo.rs`, `wayland.rs`, `libei.rs`,
  `keymap.rs`, `keymap2/`.
- Features: `default = ["x11rb"]` — pure-Rust XTest over x11rb, **no
  ashpd**. `wayland` = wayland-client + wlr protocols
  (virtual-pointer/virtual-keyboard — wlroots only, no ashpd).
  `libei_tokio`/`libei_smol` = RemoteDesktop portal via `reis` + `ashpd`.
- **Decision: enable `wayland` only.** `libei_*` features pull a third
  ashpd (0.12) with conflicting runtime features; GNOME/KDE portal input
  is implemented over our own ashpd 0.13 `remote_desktop` client instead.

### rdev 0.5.3 — global hotkey / input listening

- `src/linux/`: `listen.rs`, `grab.rs`, `simulate.rs` — X11 via XRecord/
  XInput2; `unstable_grab` feature = evdev path (root-adjacent, skip).
- X11 only. Wayland global hotkey = `ashpd` `global_shortcuts` portal
  (KDE + GNOME implement it; compositor-dependent → capability-flagged).

### atspi 0.30.0 — accessibility channel

- zbus-based AT-SPI2 client; `atspi-common` 0.14, optional
  `atspi-proxies`. Session bus — works under both X11 and Wayland
  sessions, needs `at-spi2-core` runtime (registry + bus launcher).
- Desktop-app AX coverage is toolkit-dependent (GTK/ATK good; Qt varies).

### wl-cast 0.2.3 — wlroots capture/input

- `capture/`, `input/`, `encode/` — wlr-screencopy + virtual input for
  wlroots compositors (Sway et al.). Not GNOME/KDE.

### ashpd 0.13.13 — portals (our direct dep)

- `default-features = false` (required — its `tokio` default hard-fails
  alongside gpui's `async-io`; see tech-stack.md gotchas).
- Module features available: `remote_desktop`, `screencast`,
  `screenshot`, `global_shortcuts`, `pipewire`, `raw_handle`,
  `input_capture`. Runtime feature `async-io` comes via gpui's own
  enablement; adding module features to our dep is safe.

## ashpd version splat (accepted, deny `dupes = "warn"`)

| Version | Pulled by | Features |
|---|---|---|
| 0.13.13 | our dep + `gpui_platform_linux` | `async-io` + our portal modules |
| 0.14.3 | `xcap` (unconditional Linux dep) | `async-io`, `pipewire`, `screencast`, `screenshot` |
| ~~0.12~~ | `enigo` `libei_*` features — **not enabled** | — |

Two copies is legal (both compiled fine under WI-1 gate); a third would
be gratuitous — do not enable enigo `libei_*`.

## Backend selection strategy

`XDG_SESSION_TYPE` + `WAYLAND_DISPLAY` + compositor probe at runtime:

- `x11` → xcap xcb + enigo x11rb + rdev XRecord + atspi. Full coverage.
- `wayland` wlroots (Sway etc.) → xcap portal capture or wl-cast;
  enigo `wayland` feature or wl-cast input; portal GlobalShortcuts.
- `wayland` GNOME/KDE → xcap portal capture (consent dialog per session
  unless persist token); input via our ashpd `remote_desktop`
  (best-effort — portal availability varies); GlobalShortcuts portal.
- Every leg reports into `ComputerCaps`; absent legs surface as
  capability=false, never silent failure.

## Dev/CI test environment caveat

- This dev host is WSL2 + WSLg: X11 apps run under XWayland. The X11
  code paths exercise but `xcap` sees only X11 windows — there is no
  real "desktop" to capture. AT-SPI needs `at-spi2-core` + a session
  bus WSLg doesn't provide → manual validation on real hardware/VM.
- CI: `xvfb` + `dbus-run-session` + `at-spi-bus-launcher` gives a real
  X11 display + a11y bus headlessly — viable for the `Computer` impl
  integration tests. Wayland portal paths stay manual-validated.
