# Option analysis — macOS overlay click-through

## A. `objc2`/`objc2-app-kit` msg_send on the NSWindow (recommended)
`HasWindowHandle` → `AppKitWindowHandle` → NSView* → `window` → `setIgnoresMouseEvents:`.
Two cfg(macos) deps that `gpui_platform_macos` already links transitively — net-new weight
≈ zero. Whole-window toggle only, which matches our model: overlay windows are *always*
click-through (annotations are draw-only; the bar is the interactive window).

- Pros: ~20 lines of msg_send; boolean semantics match our usage exactly; no region math.
- Cons: needs `unsafe` msg_send (mitigate with `objc2-app-kit`'s typed API where it covers
  NSView/NSWindow — `window.setIgnoresMouseEvents(true)` is a real typed method).

## B. `set_input_region` cross-platform call
Already called by `apply_click_through` — but it's a **trait no-op** on macOS (verified
`gpui-0.3.0/src/platform.rs:1483`). Calling it would compile and silently do nothing —
worse than absent.

## C. Per-pixel input regions (custom NSView hit-testing)
SkyDive-style "clicks pass except on annotations" needs `hitTest:` overrides inside gpui's
view — not reachable without patching gpui. Out of scope; whole-window ignore matches the
Linux/Windows behavior we shipped anyway.

## Decision
**A** — `MacPopup` backend arm in `window.rs`; `apply_click_through` gains an
`#[cfg(macos)]` arm doing view→window→`setIgnoresMouseEvents`. Deps: `objc2`,
`objc2-app-kit`, `objc2-foundation` under `cfg(target_os = "macos")`.
