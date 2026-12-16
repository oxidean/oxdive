# Plan: WI-0014 macOS substrate

## S1 — deps + `macos/mod.rs` skeleton + grant probes
- `Cargo.toml` cfg(macos) deps: `objc2`, `objc2-app-kit`, `objc2-foundation`, `xa11y`
  (already global? check — move under cfg(macos) if linux/unused there), `core-graphics`
  for the preflight (already in tree via xcap — explicit dep for `access::` module).
- `computer/macos/mod.rs`: `MacComputer { capture, input, ax, events }` legs-optional,
  `Computer` impl, `probe()` → `GrantStatus` triple; `GrantStatus` type in `computer/mod.rs`.
- Red: unit tests on a `Probe` seam (cfg-mocked grant provider fn → caps-false per leg).
- Gate: `cargo test -p oxdive` green on Linux (macOS code cfg'd out, seams tested).

## S2 — `macos/capture.rs` + `macos/input.rs`
- `MacCapture`: `ScreenCaptureAccess::preflight()` gate → `xcap` Monitor capture, same
  `Frame` shape + `FrameDiff` as other legs.
- `MacInput`: shared `enigo_input` ctors (`new()`/`new_display()`); cfg arm drops
  `set_dpi_awareness` on macos; AX-trusted preflight → caps.
- Gate: compiles on macOS CI; Linux still green.

## S3 — `macos/ax.rs` on xa11y + `macos/events.rs`
- `MacAx`: `xa11y` Provider connect → `Ax` trait impl; selector→`find_elements` mapping
  with DFS fallback; bounds via element frame attrs; timeout + app-blacklist parity.
- `RdevInputEvents` construction site for macOS (shared module) + Cmd-modifier chord
  table (id 0/1/2 per macos-chords ADR); tap-failure → empty-stream degrade.
- Gate: unit tests on selector-mapping seam (pure fn — testable on Linux);
  construction+degrade testable on CI.

## S4 — overlay `MacPopup` + click-through + un-gating sweep
- `OverlayBackend::MacPopup` arm in `backend_for`; `apply_click_through` cfg(macos):
  `AppKitWindowHandle→NSView→window→setIgnoresMouseEvents:` via objc2-app-kit typed API.
- cfg sweeps: `#[cfg(any(linux, windows))]` → `cfg(unix)` across `ui/`, `computer/mod.rs`
  module decl, `main.rs` `HostComputer`/`session_overlay_backend`, `mcp` host arm.
- `rdev_events`/`enigo_input`/`resolve_action`/`displays` already shared (WI-11).
- Gate: `cargo check` on macos-latest CI leg green; xwin + Linux gates green.

## S5 — `check-macos-native` CI job + TCC-aware display tests
- New job mirroring `check-windows-native` on `macos-latest`: check, clippy, test.
- Gate helper: `gate_skip_if_tcc_ungranted()` in the display-test module — asserts the
  caps-false degrade, skips live asserts.
- tech-stack.md: macOS section (floor 14, TCC triple, signing gotcha, CI-verify note).
- Gate: CI green on the PR commit; fmt/clippy/deny/doc + windows-xwin all green locally.

## S6 — `OXDIVE_PROBE` macOS arms
- Probe arm: print `probe()` triple + per-leg caps + (granted? live capture/ax sample :
  skip note). Compile-verified on CI; live run deferred to Jesse's Mac.
- PLAN tick on shipped transition.

Deps: S1→S2/S3 parallel-able but serial for sanity; S4 needs S1; S5 last; S6 trivial.
Verification: hermetic unit tests (grant-mock seams) + CI macOS leg as compile+degrade gate.
