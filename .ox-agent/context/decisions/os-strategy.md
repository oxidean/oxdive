# Decision: per-OS substrate strategy and sequencing

Status: accepted 2026-12-15 (WI-0001 brainstorming; sequencing per user
call — Linux first).

## Decision

One `Computer` trait, three cfg-gated backends in `crates/oxkite/src/
computer/`. Ship order: **Linux → Windows → macOS**.

### Linux (WI-0002) — first-class, two flavours

- **X11: full support.** `xcap` XCB capture, `enigo` XTest input,
  AT-SPI via `xa11y`/`atspi` (timeouts + blacklist for hanging apps —
  crib `nimbusxr/axx` lessons), `rdev` hotkey, X11 input-shape
  click-through overlay.
- **Wayland: best-effort, honest degradation.** wlroots via `wl-cast`
  (ext-image-copy-capture / virtual-input); GNOME/KDE via `ashpd`
  RemoteDesktop+ScreenCast portals + PipeWire (`xcap` consumes). Known
  gaps — no guaranteed always-on-top, no global hotkey protocol (portal
  GlobalShortcuts where offered), no cursor-position protocol, per-session
  portal consent — surface via `Computer::capabilities()` and docs.
- Dev loop on WSLg (Wayland+XWayland); bare-metal GNOME/KDE/wlroots
  validation is a release gate, not a per-commit gate.

### Windows (WI-0011) — second

`xcap` DXGI/WGC capture, `enigo` SendInput, `uiautomation` (+`xa11y`)
UIA+IA2, `rdev`. Integrity-level limits documented (SendInput can't cross
into elevated windows → UIA Invoke fallback; uiAccess decision deferred).
Testable from this host.

### macOS (WI-0014) — third, spike-first

`xcap`/`scap` ScreenCaptureKit (mandatory — `CGDisplayCreateImage` removed
in macOS 26), `enigo` CGEvent (silent-fails without AX grant — probe
`AXIsProcessTrusted` at start), `xa11y-macos`/objc2 AX — the least-tested
leg, so WI-0014 opens with a spike. Three TCC grants onboarded via
permission UX (WI-0015); sign even dev builds. Needs Jesse's hardware or
CI runner — can't be exercised from WSL.

## Rationale

- User called Linux-first; it also serves the stated packaging goal
  (PKGBUILD/AUR on Arch) and the WSL dev loop.
- Wayland "best-effort" is honesty, not laziness: upstream protocol gaps
  make full parity impossible today; capabilities() reports what's real.
- macOS last: hardest permissions, least-tested Rust AX, no local test
  path — sequencing it last keeps the vertical slice unblocked.

## Rejected alternatives

- Windows-first (initial recommendation pre-Linux-call) — superseded by
  user direction; still second because host-testable.
- macOS-first (SkyDive parity) — untestable here; slowest loop.

## Risks accepted

- Wayland coverage will ship partial and documented; some compositors
  (GNOME remote-desktop consent UX) may never feel native.
- macOS leg is schedule-risky (hardware dependency) — WI-0014 spike
  de-risks it before polish.
