# Spec: Computer substrate on macOS

scope: third-OS `Computer` impl behind cfg(macos) — capture/input/AX/events legs, overlay +
bar un-gating, permission probing, CI verification leg. Floor macOS 14.
covers:
  - crates/oxkite/src/computer/macos/**
  - crates/oxkite/src/computer/mod.rs
  - crates/oxkite/src/computer/enigo_input.rs
  - crates/oxkite/src/computer/rdev_events.rs
  - crates/oxkite/src/ui/overlay/**
  - crates/oxkite/src/ui/bar/**
  - crates/oxkite/src/main.rs
  - crates/oxkite/src/mcp/mod.rs
  - .github/workflows/ci.yml
  - crates/oxkite/Cargo.toml
  - .ox-agent/context/standards/tech-stack.md

## Contracts

1. `MacComputer` (`computer/macos/mod.rs`) composes four optional legs behind
   `ComputerCaps`; `new()` never fails on a partial-grant state; `probe()` returns
   `GrantStatus { screen_recording, accessibility, input_monitoring }` for UI/WI-15.
2. `MacCapture` — `xcap` `Monitor::all()`/`capture_image()` gated by
   `core_graphics::access::ScreenCaptureAccess::preflight()` at construction;
   ungranted → `caps.capture=false`, `observe()` surfaces grant context via `warnings` (WI-0018) when AX survives; `Err` only when frame is the sole requested channel.
3. `MacAx` — unified `xa11y` `Provider` inside the `Ax` trait (`apps`, `tree`, `find`,
   `bounds`); `Provider::new()` error = AX untrusted → `caps.ax=false`.
   `xa11y::find_elements` backs selector resolution where it maps; element ops route
   through the leg per `Ax`-trait semantics — `resolve_action` stays provider-agnostic.
4. `MacInput` — shared `enigo_input.rs` (already platform-agnostic); macOS ctor omits
   `set_dpi_awareness()` (Windows-only call — the cfg in `enigo_input` gets a macos arm
   that skips it). Reports `caps.input_*=false` when AX untrusted (CGEvent silent-fail).
5. `RdevInputEvents` — shared `rdev_events.rs` unchanged; macOS spawn surfaces CGEventTap
   creation failure as an empty-stream leg + status note (Input Monitoring ungranted).
   Chords: `Cmd+Alt+Space` summon (id 0), Esc×2 stop (id 1), `Cmd+Alt+V` voice (id 2) —
   macOS uses Cmd-modifier chord equivalents; `ChordTracker` unchanged (it consumes
   `rdev::Key` which is platform-uniform).
6. Overlay — `OverlayBackend::MacPopup`: `WindowKind::PopUp` + transparent +
   click-through via `AppKitWindowHandle → NSView → window → setIgnoresMouseEvents`
   in `objc2-app-kit` typed calls under cfg(macos); `apply_click_through` gains the
   macos arm. New cfg(macos) dep: `objc2-app-kit` (NSView/NSWindow features —
   typed calls need nothing from raw `objc2`/`objc2-foundation`; dropped in
   review fix).
7. Un-gating — `#[cfg(any(target_os = "linux", target_os = "windows"))]` widens to
   `cfg(unix)` for `ui/` and session wiring where it means "desktop OS"; `HostComputer`
   + `session_overlay_backend` + `mcp` host arm gain cfg(macos) arms.
8. Permission surface — `probe()` triple + leg status strings; no prompting (WI-15).
9. CI — `check-macos-native` job on `macos-latest`: `cargo check`, `clippy -D warnings`,
   `cargo test`; env-gated display tests assert caps-false degrade (grants absent on CI)
   and skip live-path asserts via a TCC-aware skip helper.

## Non-goals
Signing/notarization/TCC walkthrough UX (WI-15); `rdev::grab`/`unstable_grab`;
`event_source_user_data` marker plumbing (rdev doesn't surface it); per-pixel
input regions; iOS.

## Acceptance criteria
- [ ] `MacComputer::new` + `probe()` + all four legs compile under cfg(macos)
- [ ] caps-false degrade honored per leg (unit tests on grant-mock seams)
- [ ] `OverlayBackend::MacPopup` + `apply_click_through` macos arm compile; objc2 deps cfg'd
- [ ] `ui/` + `main.rs` + `mcp` host arms cover cfg(macos); `HostComputer` alias exists
- [ ] `check-macos-native` CI leg added (check+clippy+test on macos-latest)
- [ ] TCC-aware gate: display tests assert degrade on ungranted host, skip live asserts
- [ ] fmt + clippy clean on macOS target (CI-verified); Linux/Windows gates still green
- [ ] `OXKITE_PROBE` probe binary covers macOS legs (compile-verified on CI; run deferred)
