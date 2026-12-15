# WI-0002 shipping notes — Linux computer substrate

## What ships

`LinuxComputer` — the Linux `Computer` implementation composing four
optional legs behind `ComputerCaps`:

- **X11 (full)**: xcap capture + bbox FrameDiff, enigo x11rb input
  (move/click/double/drag/scroll/type/key-chords), rdev global hotkey
  (`Ctrl+Alt+Space` summon, `Esc`×2 stop), AT-SPI tree + selector
  resolution with bounds-hint fallback.
- **Wayland (best-effort)**: xcap's portal capture path; portal
  RemoteDesktop input + GlobalShortcuts hotkey on GNOME/KDE; enigo
  `wayland` (wlr virtual-input) on wlroots. Legs come up only when the
  substrate answers — `ComputerCaps` reports honest per-leg flags.
- `resolve_action` rewrites every `Target`/`Point` (incl. drag
  waypoints) to global-coord points before dispatch — display-relative
  contract coords never reach the backends raw.
- AT-SPI walk: IPC timeouts, MAX_DEPTH/MAX_NODES budget, per-app
  blacklist on unresponsive apps.
- CI: `substrate display tests` step runs the env-gated display suite
  under `dbus-run-session`+`xvfb-run` (`OXDIVE_TEST_DISPLAY=1`).

## Release notes

Users see nothing yet — this is substrate plumbing for WI-0003..WI-0006
(overlay, bar, executor, provider). Operator-visible: `cargo test`
stays hermetic (29 tests), `deny.toml` now allows NCSA, CI gained an
xvfb/dbus test step.

## Rollout evidence

- `cargo fmt --check`, `clippy --all-features -- -D warnings`,
  `deny check`, `doc`, `check` — green (29/29 unit tests).
- Display-gated suite: input-lex/ax legs verified on WSLg
  (`:0` XWayland); capture leg's xcb-GetImage path fails on WSLg by
  platform limitation — real xvfb in CI is the gate (substrate-testing
  ADR).
- enigo `libei_*` never enabled — lockfile: ashpd 0.13.13 + xcap's
  0.14.3 only (no third ashpd).
- Gate state: `cargo test` 29/29; display tests 3 ignored unless
  `OXDIVE_TEST_DISPLAY=1`.

## Rollback

Revert commits `74cbd33` + `0004885` (additive modules; legs degrade
to `Option::None` — no compile failure from partial reverts).
`deny.toml`'s NCSA line is safe to keep or drop independently.

## Outstanding gates / notes

- `shipping → shipped` is `gate: human` — requires
  `ox-agent transition WI-0002 shipped --by <name>`.
- PLAN.md WI-2 row gets its shipped marker at that transition.
- Spec promoted to `context/specs/computer-substrate-on-linux-…`.
- Residual (documented): AT-SPI real-widget resolution unverified on
  bare-metal (release gate); F-keys absent on the portal leg; observe()
  captures primary display only.
