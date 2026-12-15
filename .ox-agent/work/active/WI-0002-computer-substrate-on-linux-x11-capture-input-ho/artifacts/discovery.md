# WI-0002 discovery — Linux computer substrate

Sources: `context/research/rust-linux-substrate.md` (new, verified against
vendored crate sources), `context/research/substrate.md` (OS primitives —
language-agnostic), `context/specs/foundations-…` (Computer contract),
`context/decisions/{crate-topology,os-strategy,language-and-ui}.md`.

## Scope understanding

Implement `oxdive-core::computer::Computer` for Linux in the bin crate's
`computer/` module (WI-1 reserved the location; crate-topology ADR keeps
substrate impls in the bin, contracts in core). Coverage: X11 full,
Wayland best-effort.

## Verified crate facts (vendored sources, not assumed)

- **xcap 0.10.1** — `src/linux/xorg_capture.rs` (xcb) +
  `wayland_capture.rs` (ashpd ScreenCast/Screenshot + pipewire), monitor
  and window capture, no feature gates needed. Wayland path carries a
  per-session portal consent prompt.
- **enigo 0.6.1** — `default = ["x11rb"]` gives pure-Rust XTest input.
  `wayland` feature adds wlr virtual-pointer/keyboard (wlroots only, no
  portal). `libei_*` features pull a third ashpd (0.12) — **not
  enabled**; GNOME/KDE portal input goes over our own ashpd 0.13
  `remote_desktop` client instead.
- **rdev 0.5.3** — XRecord/XInput2 global listen on X11. Wayland hotkey
  = our ashpd `global_shortcuts` client (KDE/GNOME dependent →
  capability-flagged).
- **atspi 0.30.0** — pure-Rust AT-SPI2 over zbus (+`atspi-proxies`),
  works under X11 and Wayland sessions; needs `at-spi2-core` runtime.
- **wl-cast 0.2.3** — wlroots capture/input alternative for Sway-class
  compositors.

## Risks / landmines found

1. **ashpd version splat (accepted)**: 0.13.13 (ours+gpui) + 0.14.3
   (xcap, unconditional). Cargo-deny `dupes=warn` tolerates. Enabling
   enigo `libei_*` would add a third (0.12) — rejected.
2. **ashpd 0.13 module features must be added to our dep** —
   `default-features = false` stripped everything; WI-2 needs
   `["remote_desktop", "global_shortcuts", "screencast", "screenshot",
   "pipewire", "raw_handle"]`. Runtime `async-io` rides gpui's
   enablement; must never add `tokio`.
3. **WSLg dev-host caveat**: X11 paths exercise under XWayland but no
   real desktop exists to capture; AT-SPI needs a session bus WSLg
   lacks → CI uses `xvfb` + `dbus-run-session` + `at-spi-bus-launcher`
   for real integration coverage; portal paths stay manual-validated.
4. **Wayland is genuinely partial**: capture = portal (consent each
   session), input = wlroots (enigo) or portal remote-desktop
   (best-effort), hotkey = portal global-shortcuts (KDE/GNOME only).
   `ComputerCaps` flags are the honest-API mechanism, not silent gaps.

## Open questions for brainstorm/spec

- Single `LinuxComputer` with runtime backend detection
  (XDG_SESSION_TYPE + compositor probe) vs per-backend structs behind a
  dispatcher — the former, per os-strategy ADR's session detect.
- Frame diffing: `Observation.diff` on X11 can be cheap
  (xcb region/compare); portal path is full-frame only → diff=None is
  legal per contract?
- Whether `wl-cast` belongs in this WI or defers to a later polish WI
  (its compositor coverage overlaps enigo-wayland + portal anyway).
