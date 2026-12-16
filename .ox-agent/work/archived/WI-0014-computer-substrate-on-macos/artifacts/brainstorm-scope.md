# Option analysis — scope & InputEvents degrade

## Scope question: what must ship vs what degrades?

### InputEvents without Input Monitoring
CGEventTap creation fails without the grant → the rdev listener can't start.
- **A (recommended)**: leg constructs, reports `events=None`-equivalent caps state, status
  carries "Input Monitoring not granted — hotkeys/takeover degraded"; bar buttons remain
  functional (stop is in-app). Same precedent as the Wayland portal legs caps-false model.
- **B**: fail `MacComputer::new` — rejected: kills the whole session over a
  partially-granted state; inconsistent with leg-optional architecture.

### `observe()`/`act()` under partial grants
Screen Recording off → `observe` errors once, caps.capture=false; Accessibility off →
act/observe-ax degrade; both reported per-leg at construction (see permissions analysis).

### macOS 13/14+ floor
ScreenCaptureKit requires macOS 12.3+ (capture) / 14+ for `SCShareableContent` ergonomics;
`CGDisplayCreateImage` died in macOS 26 anyway → floor = **macOS 14** (Sonoma), CI's
`macos-latest` is 15+. Document floor in tech-stack.md + README badge.

### uiAccess analog
None — macOS has no integrity-level split for input; the only boundary is TCC. Simpler
than Windows.

## Decision
Legs optional + caps-false degrade (A); floor macOS 14; no Integrity-level concept.
