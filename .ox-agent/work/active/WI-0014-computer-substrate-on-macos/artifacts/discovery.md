# WI-0014 discovery — Computer substrate on macOS

## Goal (from PLAN.md / packet)
Third OS substrate: `xcap` SCK + `enigo` CGEvent + `xa11y-macos` AX legs, plus un-gating the
overlay/bar shells to macOS. "Least-tested leg → spike first." Verification was flagged
"needs Mac access or CI runner" — resolved below.

## Substrate facts (verified against vendored sources)

### Capture — `xcap` macOS backend exists
`xcap/src/macos/{impl_monitor,impl_window,capture,hdr}.rs` — ScreenCaptureKit under the same
`Monitor::all()` / `capture_image()` API our X11/Windows legs already call. The shared
`displays()` helper in `computer/mod.rs` needs no change.

**TCC gate**: Screen Recording permission. `core-graphics 0.25::access::ScreenCaptureAccess::preflight()`
wraps `CGPreflightScreenCaptureAccess` — cheap startup probe, no prompt. Without the grant
`capture_image()` fails/errs — leg should report `caps.capture=false` + degrade rather than
error per-frame (same contract as the portal leg).

### Input — `enigo` macOS backend exists
`enigo/src/macos/macos_impl.rs` — CGEvent posting with `event_source_user_data` field; Enigo
tags every event with `enigo::EVENT_MARKER` (settable via `Settings::event_source_user_data`,
readable via `get_marker_value()`). **However** rdev's `Event` does not surface user_data on
any platform — so the marker is unusable on our listener path. Suppression stays the
`ActuationLog` time-window model shared from WI-11 (`enigo_input.rs` is already extracted and
platform-agnostic — `new()`/`new_display()`/`act_with`/`scroll`/`enigo_key` compile for macOS
unchanged; `set_dpi_awareness()` is a Windows no-op — the cfg call needs gating).

**TCC gate**: CGEvent posts **fail silently** without Accessibility permission (substrate
digest item 2). Probe `safe_ax_is_process_trusted` at leg construction; report
`caps.input_* = false` + clear status rather than dropping events quietly.

### AX tree — `xa11y` unified API + `xa11y-macos` backend
- `xa11y` is already a declared dep (v0.16.4); `xa11y-macos =0.16.4` is its
  `cfg(target_os = "macos")` backend — AXUIElement wrapper with `exception_safe.m` ObjC shim
  (build script compiles ObjC → needs real macOS toolchain; CI-runner only).
- `Provider` surface: `list_apps`, `app_by_pid`, `focused_app`, `find_elements` (+group/prefix),
  `app_windows`, `app_roots`, element ops (`press`/`focus`/`scroll_into_view`…) — a much richer
  tree surface than our AT-SPI leg's raw `AccessibleProxy` walk.
- **Permission**: `xa11y-macos` construction checks `AXIsProcessTrusted` — `Provider::new()`
  errors when untrusted, so leg construction IS the probe. `accessibility_grant_instructions()`
  returns the user-facing walkthrough text (reuse in WI-15 onboarding UX).
- **Signing gotcha**: TCC grants bind to code signature — unsigned dev builds re-prompt every
  rebuild. Mitigation is WI-15 (signing) + docs; leg just reports status.

### Global hotkey / activity — `rdev` macOS backend exists
`rdev/src/macos/listen.rs` — `CGEventTap` at `HID`/`ListenOnly`; same `listen(cb)` surface as
Linux/Windows. **The shared `rdev_events.rs` module (extracted in WI-11) works unchanged.**
- **TCC gate**: Input Monitoring permission — tap creation fails without it.
- No LLKHF-equivalent: `unstable_grab` (`rdev::grab`) exists but swallows events via the
  session tap — same trade-off as Windows; stay ListenOnly. Takeover detection stays
  Activity-classification (identical trade to WI-11's rdev leg).

### Overlay — GPUI macOS backend verified
`gpui_platform_macos/src/window.rs`:
- `WindowKind::PopUp` → `NSPanel` + `NonactivatingPanel` + `NSPopUpWindowLevel` +
  `CanJoinAllSpaces | FullScreenAuxiliary` — always-on-top transparent nonactivating overlay,
  space-joining (visible over fullscreen apps — better than X11 PopUp semantics).
- **Click-through**: `PlatformWindow::set_input_region` is a **trait-level no-op** on macOS
  (only Wayland implements it). The real path is `-[NSWindow setIgnoresMouseEvents:YES]` via
  `HasWindowHandle` → `AppKitWindowHandle` (yields `native_view` = NSView ptr) →
  `[view window]` → `setIgnoresMouseEvents:`. Needs `objc2` + `objc2-app-kit` cfg(macos) deps
  (already in tree transitively via `gpui_platform_macos` — explicit dep for our msg_send).
- `Backend::current()` on macOS → new `OverlayBackend::MacPopup` arm; `apply_click_through`
  becomes: Wayland=`set_input_region`, X11=XShape, Windows=exstyle, macOS=ignoresMouseEvents.

### Bar/session shell — platform-agnostic already
WI-11 un-gated `ui/` to `cfg(any(linux, windows))`; same one-line widen to `unix`/`not(ios)`.
`shell.rs`'s `OverlayBackend` param (WI-11 change) already decoupled it from `SessionKind`.

## Verification path (resolved)
- **No local compile**: `xa11y-macos` build script compiles `.m` ObjC + gpui links
  Metal/AppKit — no viable Linux→macOS check without an SDK toolchain (osxcross needs an
  Apple SDK tarball we can't fetch; zigbuild can't satisfy gpui's framework/link needs).
- **CI runner**: GitHub `macos-latest` = real arm64 Mac + WindowServer. Public repo → free.
  Add `check-macos-native` leg mirroring `check-windows-native`: `cargo check` + `clippy` +
  `cargo test` on the workspace, plus the env-gated display tests **with a TCC-aware skip**
  (legs report caps=false where ungranted; tests assert the degrade, not the capability).
- **SIP/TCC limit**: grants can't be set non-interactively on CI (`tccutil` writes blocked) —
  live ax/capture/input legs verify as "constructed + reported caps=false" on CI; true
  granted-path verification needs Jesse's Mac or stays gated-unverified. The fallback chain
  (no-TCC degrade) is itself spec'd behavior and *is* verifiable on CI.

## Decision queue for brainstorm
1. **AX crate**: unified `xa11y` provider vs raw `objc2`+`accessibility` — xa11y is already a
   dep and purpose-built; its richer `find_elements` surface may obsolete part of our
   `resolve.rs` selector walk on macOS. Question: use xa11y `Provider` API directly or keep
   the atspi-style `Ax` leg trait over it?
2. **Click-through**: `objc2` msg_send path vs `macos-accessibility-client`-style wrapper
   crate — direct `objc2-app-kit` is the minimal dep (gpui already links it).
3. **TCC probing**: preflight at construction vs lazy-first-use — construction-time per leg,
   matching WI-2/11 capability reporting.
4. **Scope cut**: rdev `listen` needs Input Monitoring — if ungranted, InputEvents leg
   reports empty (bar still works via in-app buttons; Esc×2/summon degraded). Accept as
   caps-false or block construction?
5. **Verification bar**: CI check+clippy+tests as the merge gate, with live-granted runs
   deferred to WI-15 onboarding or a Jesse-host probe — honest and consistent with WI-11's
   local-verify→CI pattern inverted (CI IS the verify host here).
