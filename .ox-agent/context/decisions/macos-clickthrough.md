# Decision: `setIgnoresMouseEvents` via objc2 for macOS overlay click-through

Status: accepted 2026-12-16 (WI-0014 brainstorming).

## Decision

`OverlayBackend::MacPopup` — `WindowKind::PopUp` (maps to `NSPanel` +
`NonactivatingPanel` + `NSPopUpWindowLevel` + `CanJoinAllSpaces |
FullScreenAuxiliary` on macOS) with click-through via
`HasWindowHandle → AppKitWindowHandle → NSView → window →
setIgnoresMouseEvents(YES)` using `objc2`/`objc2-app-kit` typed APIs
under `cfg(target_os = "macos")`.

## Rationale

- `PlatformWindow::set_input_region` is a trait-level no-op on macOS —
  the only real mechanism is `-[NSWindow setIgnoresMouseEvents:]`.
- Whole-window boolean matches our model exactly (overlay is draw-only;
  the bar is the interactive window).
- `objc2-app-kit` is already linked transitively via gpui_platform_macos.

## Rejected

- `set_input_region` call — compiles, silently does nothing on macOS.
- Per-pixel hit-testing — unreachable without patching gpui's NSView.

## Risks

- `unsafe` msg_send surface — confined to one cfg(macos) helper using
  typed `objc2-app-kit` methods where available.
