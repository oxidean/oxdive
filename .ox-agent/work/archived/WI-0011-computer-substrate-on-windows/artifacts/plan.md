# WI-0011 implementation plan — Windows substrate + parity

Stage order chosen so shared-module extraction lands first (no behavior
change), legs second, UI un-gating third, verification last. Every stage
ends with a gate command; the Windows-target gates run via `cargo xwin`
until S5, when the native host gate takes over.

## S1 — Extract shared `RdevInputEvents` + chord table

- Move `Chord`, `ChordTracker`, `classify_event`, `RdevInputEvents` from
  `computer/linux/x11.rs` → new `computer/rdev_events.rs` (pub within
  `computer`); `x11.rs` re-imports.
- Move the tracker tests with them (suppress-before-track, activity
  classification, chord firing incl. id-2 `keyv`).
- Add Windows chord naming check: same three chords, `KeyV`→`keyv`.
- **Gate:** `cargo test -p oxdive computer::rdev_events` +
  `cargo test -p oxdive linux` — Linux stays green.

## S2 — `computer/windows/` legs

- `mod.rs`: `WindowsComputer` (Option legs, `last_frames`, `detect()` =
  `new()`), `observe`/`act` mirroring `LinuxComputer`, `displays()` via
  xcap, `ComputerCaps` from leg presence.
- `capture.rs`: `XcapCapture` — `Monitor::all()` + `capture_image()`.
- `input.rs`: `EnigoInput` — `enigo::Enigo::new(Settings::default())`
  (win backend), `act()` on resolved coords; `ActuationLog.record`/
  `record_span` before every emit; `pointer_pos` via enigo `Mouse::location`.
- `uia.rs`: `UiaAx` — worker-thread UIA (`UIAutomation::new` inside the
  thread), `resolve(sel)` walks for role/name match → `BoundingRectangle`;
  `tree()` Control-view-filtered, depth-capped; 2s recv timeout +
  process blacklist; COM uninit on thread exit. `AxNode` fill:
  role/name/bounds/children (no `states` field — checked).
- `computer/mod.rs`: `#[cfg(windows)] pub mod windows` real impl
  replacing the stub; `pub use windows::WindowsComputer`.
- Unit tests: leg-construction under missing pieces (no display needed —
  UIA leg reports unavailable cleanly).
- **Gate:** `cargo xwin check -p oxdive --target x86_64-pc-windows-msvc`
  + `cargo xwin clippy` zero warnings + Linux `cargo test` still green.

## S3 — UI un-gating: overlay + bar on Windows

- `ui/overlay/clickthrough.rs` (new): `#[cfg(windows)]`
  `apply(hwnd)`/`clear(hwnd)` via `SetWindowLongPtrW` (+`WS_EX_LAYERED|
  WS_EX_TRANSPARENT|WS_EX_NOACTIVATE`); HWND from `raw_window_handle()`.
- `ui/overlay/window.rs`: `#[cfg(windows)]` backend — `WindowKind::PopUp`,
  transparent appearance, click-through applied post-`open_window`;
  `run_with_display` keeps the `OverlaySurface` retained (no early-drop
  regression — the WI-3 lesson).
- `ui/bar/**`, `ui/mod.rs`, `main.rs`: un-gate `run`/`bar`/`mcp-serve`/
  `overlay-probe`/`bar-probe` to `not(macos)`; `WindowsComputer::detect()`
  as substrate ctor; voice module un-gates (cpal WASAPI compiles).
- Keep genuinely-Linux pieces gated: portal/wayland legs, xcb-shape,
  `detect.rs` session probing.
- **Gate:** `cargo xwin check --workspace` + `cargo xwin clippy -D warnings`;
  Linux `fmt`/`clippy`/`test` stay green.

## S4 — Native host gate + display-gated tests + CI

- robocopy-sync (or file-clone) repo → `C:\Users\Jesse\oxdive-build`;
  `cargo.exe check|clippy|test|build` natively.
- Display-gated probes (`OXDIVE_TEST_DISPLAY=1`): `overlay-probe`,
  `bar-probe`, capture/construct tests on the live desktop —
  non-invasive only.
- `.github/workflows/ci.yml`: `windows-latest` job —
  `cargo check` + `clippy --workspace -- -D warnings` +
  `cargo test --workspace`.
- `mcp-serve` stdio JSON-RPC smoke on Windows.
- **Gate:** all native commands green; CI file lints; `git` clean.

## S5 — Docs + residual polish

- `tech-stack.md` gotchas: xwin usage, host interop build pattern,
  uiAccess limitation, LLKHF_INJECTED blindness.
- `context promote` the spec post-verify.
- **Gate:** final `xwin` + native + Linux sweeps green.
