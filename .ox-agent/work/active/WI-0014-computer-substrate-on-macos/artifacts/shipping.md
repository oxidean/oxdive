# Shipping — WI-0014 Computer substrate on macOS

## What ships

`MacComputer` — the macOS `Computer` substrate: four optional legs behind
`ComputerCaps`, TCC-grant-driven, `new()` never fails on partial grants.

- **Capture** — `MacCapture`: xcap ScreenCaptureKit frames, gated by
  `ScreenCaptureAccess::preflight()` at construction (Screen Recording).
- **Input** — shared `enigo_input` (CGEvent path); macOS ctor uses
  `Settings::default()` (the DPI call lives in the Windows helper only).
- **AX** — `Xa11yAx`: unified `xa11y::Provider` for tree/resolve; grant probe is
  a direct `AXIsProcessTrusted` extern (no conflation with Screen Recording,
  no `XA11Y_ACCESSIBILITY_SOURCE` env leak).
- **Input events** — `RdevInputEvents::new_macos`: Cmd-based chord table
  (Cmd+Alt+Space summon, Esc×2 stop, Cmd+Alt+V voice); Input Monitoring probed
  via synchronous `CGEventTap::new` (creation, not delivery — documented).
- **Overlay** — `OverlayBackend::MacPopup`: `WindowKind::PopUp` + click-through
  via typed `objc2-app-kit` (`NSView::window` → `setIgnoresMouseEvents`).

`capabilities()` reports leg presence (linux/windows parity). `observe()`
errors once with grant context when a frame is requested ungranted.
`act()` intercepts `Wait` at substrate level and breaks on first failure.
`probe()` returns `GrantStatus { screen_recording, accessibility,
input_monitoring }` for the WI-0015 permission UX.

## Evidence

- `cargo fmt`/`check`/`clippy --all-targets` clean; `cargo test` 200+1 pass,
  8 ignored behind `OXDIVE_TEST_DISPLAY`.
- `check-macos-native` CI leg (`.github/workflows/ci.yml`): `cargo check`,
  `clippy -D warnings`, `cargo test` on `macos-latest` — the compile+lint
  enforcement for `cfg(macos)` code (no local macOS toolchain).
- `OXDIVE_PROBE=1` prints caps + grant triple on macOS hosts.
- Code review: 2 critical + 5 major + minors found and fixed (081fc4c);
  verdict pass_with_notes. Verify: pass.

## Rollout

Purely additive — every macOS symbol is `cfg(macos)`-gated; Linux/Windows
legs untouched and green. First real-hardware validation: `OXDIVE_PROBE=1
cargo run` on a granted Mac; TCC prompts are a WI-0015 concern.

## Rollback

`git revert 0d6e542 081fc4c 56aa218` — zero effect on shipped platforms
(everything lives behind `cfg(target_os = "macos")` or additive cfgs).

## Deferred

TCC prompting UX, signing/notarization, `rdev::grab`, event user-data marker
plumbing (rdev doesn't surface it), per-pixel input regions — all non-goals
per spec.
