# WI-0002 implementation plan — Linux computer substrate

Spec: `artifacts/spec.md`. ADRs: linux-backend-org, wayland-legs,
frame-diff, ax-resolution, substrate-testing.

## Stages

### S1 — deps + module skeleton (green baseline)

- `crates/oxdive/Cargo.toml`: `enigo` +`wayland`; `ashpd` +module
  features `["remote_desktop","global_shortcuts","screencast",
  "screenshot","pipewire","raw_handle"]` (no `tokio`); `atspi` +`proxies`.
- `src/computer/mod.rs` — `LinuxComputer` struct + `cfg(target_os)` gate
  + private `leg` traits (`Capture`/`Input`/`Hotkey`/`Ax`).
- `src/computer/linux/{mod,detect}.rs` — session probe table (pure
  fns over env strings → `LegPlan`).
- Verify: workspace compiles; no third ashpd in lock.
- Tests: `detect` unit tests over injected env maps.

### S2 — X11 capture + diff leg (red→green)

- `src/computer/linux/x11/capture.rs` — xcap Monitor/Window capture →
  `Frame` (RGB → our `Frame` repr).
- `src/computer/diff.rs` — bbox-diff over consecutive frames.
- Red: unit tests for diff (synthetic buffers: unchanged, small change,
  full change); xcap mapping test needs display → ignored test.
- Green: diff passes; capture wired behind leg trait.

### S3 — X11 input + hotkey legs (red→green)

- `src/computer/linux/x11/input.rs` — enigo x11rb: pointer move/click/
  drag/scroll, `Key` chord mapping (`KeyArgs`→enigo `Key`), `Type`.
- `src/computer/linux/x11/hotkey.rs` — rdev listen → `HotkeyEvent`
  stream.
- Red: key-chord mapping unit tests (all `Modifier` combos, `"+"` key,
  empty-key reject — contract edges); scroll/drag arg mapping tests.
- Green: mapping tests pass; legs construct under xvfb (ignored test).

### S4 — AT-SPI leg + Target resolution (red→green)

- `src/computer/linux/atspi.rs` — connection (timeouts + blacklist),
  tree snapshot → `AxTree`, `GetExtents` resolve → `Rect`.
- `src/computer/resolve.rs` — `Target` → coords: Ax (atspi →
  bounds_hint → err) / Point (display validation).
- Red: selector-match tests over canned tree fixtures; ladder-order
  tests (ax→hint→error); Point display-bounds validation tests.
- Green: fixtures pass; ignored test resolves a real GTK widget.

### S5 — Wayland legs (red→green)

- `src/computer/linux/portal.rs` — ashpd clients: remote_desktop input,
  global_shortcuts hotkey; capture delegates to xcap portal path.
- `src/computer/linux/wayland_wlr.rs` — enigo `wayland` leg.
- Red: leg-construction tests under simulated env (portal-less env →
  legs `None`, caps false).
- Green: construction matrix passes; portal legs best-effort
  (manual-validated; CI covers only construction-failure paths).

### S6 — LinuxComputer composition + act/observe (red→green)

- `mod.rs` — `LinuxComputer::detect()` composing legs; `impl Computer`:
  observe (compose leg results → `Observation`), act (resolve →
  dispatch → `Outcome`s, positional contract), caps.
- Red: composition tests with stub legs (injected leg fakes — the
  leg-trait seam makes this hermetic): absent legs → None fields;
  act with no input leg → `Error::Unsupported`; caps matrix.
- Green: full matrix passes.

### S7 — CI display step + docs

- ci.yml: sysdeps + `xvfb`/`dbus-x11`/`at-spi2-core`/`xdotool`; job step
  `OXDIVE_TEST_DISPLAY=1 dbus-run-session xvfb-run cargo test --
  --ignored` on the ubuntu leg.
- rustdoc on `computer/mod.rs` — leg map + honest Wayland gaps.
- Verify: full acceptance sweep + the CI step exercised (locally under
  xvfb before pushing).

## Sequencing / dependencies

S1 first (deps gate everything). S2–S5 independent of each other (per-leg
seam) — order chosen X11-first per ADR. S6 needs all legs' trait shapes
but not their internals (stub legs). S7 last.

## Rollback

Each stage is a separate commit; legs are additive modules — revert any
S2–S5 commit without breaking the build (leg absence is `None`, not
compile failure).
