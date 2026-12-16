# Research: cross-platform Go substrate for a see-and-act agent

> **Superseded 2026-12-15** — the project switched to Rust + GPUI
> (`context/decisions/language-and-ui.md`; selected crates in
> `context/standards/tech-stack.md`). Kept because the OS primitives,
> permission/TCC behavior, Wayland gaps, and prior-art links are
> language-agnostic. Treat Go library names as historical.

Feasibility: yes, in near-pure Go (`CGO_ENABLED=0` mostly achievable → cross-compilation). RobotGo 1.3.9 (Dec 2026) has build-tag-selectable pure backends; the LocalKinAI "KinKit" stack and `nimbusxr/axx`/`neru-core` prove the purego+embedded-dylib pattern on macOS. `microsoft/Hybrid-Computer-Use` (Go, MIT) already implements AX+GUI dual-channel tools on all three OSes — study/reuse.

## Abstraction

```go
type Computer interface {
    Observe(ctx) (Frame, AXTree, error)   // screenshot (+diff) and accessibility snapshot
    Act(ctx, Action) error                // canonical action dispatch
}
```

Per-OS impls; a11y-first + pixel fallback (HCU's AX/GUI split); pre-action coordinate validation.

## Per-capability library matrix

| Capability | macOS | Windows | Linux |
|---|---|---|---|
| Capture | `LocalKinAI/sckit-go` (pure-Go ScreenCaptureKit; **mandatory** — `CGDisplayCreateImage` removed in macOS 26; needs macOS 14+) | `go-mswin/screencapture` (DXGI duplication + PrintWindow fallback, CGO-free COM vtables; WGC only as DIY WinRT) | X11: `kbinani/screenshot` (X11 wire proto, pure Go). Wayland: XDG portal (one-shot, consent UX) or ScreenCast portal + **PipeWire** (no mature pure-Go consumer = biggest gap); `marang/robotgo` wlr-screencopy on wlroots |
| Input | `LocalKinAI/input-go` (CGEvent; PID-targeted injection, IME-safe unicode, paste path) | `SendInput` via robotgo `win` backend; UIA Invoke patterns for elevated-adjacent cases | X11: XTest (robotgo `x11`). Wayland: `wlr-virtual-pointer` (robotgo `wayland`) or RemoteDesktop portal + libei (robotgo `libei`). uinput = root-ish fallback |
| AX tree | `kinax-go` (purego; hit-test, menu nav) or `tentaclaw/ax` (CGO) | `auuunya/go-element` or `uandersonricardo/uiautomation` over go-ole; use `IUIAutomationCacheRequest` batching (naive walks are IPC-slow) | AT-SPI2 over `godbus/dbus/v5` (~500 LOC; crib `nimbusxr/axx` — GTK4 window-relative coords, Qt shadow offsets, timeout+blacklist for hanging apps) |
| UI shell | **Wails v3** (stable now): Frameless + AlwaysOnTop + transparent/translucent + IgnoreMouseEvents (click-through) + HiddenOnTaskbar + systray + multi-window | same, but verify per-pixel-alpha × click-through fix (PR #6691); create overlay window large+hidden then resize (hit-test freeze) | GTK/WebKitGTK transparency is compositor-dependent; X11 click-through via input-shape; **Wayland has no guaranteed always-on-top** |
| Global hotkey | `golang.design/x/hotkey` (needs mainthread + Input Monitoring) | same | X11 OK; **Wayland: no protocol** — portal `GlobalShortcuts` (KDE) or compositor binding; document gap |

Fallback UI: `getlantern/systray` + per-OS native overlay if Wails overlay constraints bite. `robotn/gohook` if full input observation (not just hotkey) is needed.

## Permissions / onboarding

- **macOS (worst):** 3 TCC grants — Screen Recording, Accessibility, Input Monitoring. Grants bind to code signature — **sign even dev builds** or every rebuild re-prompts. Probe `AXIsProcessTrusted` first: **CGEvent fails SILENTLY without AX.**
- **Windows:** no prompts at same integrity level; `SendInput` blocked into elevated windows unless `uiAccess=true` manifest + signed + Program Files (decide if needed). SmartScreen reputation → Authenticode sign releases.
- **Linux:** X11/XTest/AT-SPI need nothing. Portal paths (capture on Wayland, RemoteDesktop input) fire consent dialogs per session unless persist tokens; `persist_mode` where available.

## Build/distribution

Pure-Go targets cross-compile from any host (darwin arm64/amd64, windows, linux). Wails v3 packages DMG/NSIS/AppImage and does `darwin:sign:notarize` + cross-signing (v3.1). macOS: Developer ID + notarytool + hardened runtime. Linux Wayland deps (xdg-desktop-portal, pipewire) are runtime deps — detect at runtime.

## Prior art to crib

- `microsoft/Hybrid-Computer-Use` — Go MCP server, all three AX stacks, batched actions, coordinate validation, diff returns. Closest prior art.
- `gnanam1990/argus` — provider-agnostic Go computer-use agent; `Computer` driver iface, set-of-marks overlay, middleware (approval/redaction).
- `nimbusxr/axx` / `neru-core` — pure-Go AT-SPI + purego AX + X11 wire capture.
- `hightemp/go_computer_use_mcp_server` — simple robotgo MCP server.

## Flagged pitfalls

1. macOS 26 removed `CGDisplayCreateImage` → ScreenCaptureKit or bust.
2. CGEvent silent-fail without AX permission → probe at startup.
3. Wayland: no cursor-position protocol, no guaranteed always-on-top, no global hotkeys, GNOME has no direct capture → portals with consent UX. Wayland support = "best effort, document gaps."
4. Wails v3 Windows: transparency + click-through conflict (PR #6691); layered-window hit-test freezes at creation size.
5. AT-SPI coordinate spaces vary per toolkit/compositor; some apps hang on geometry queries → timeouts + blacklist.
6. `SendInput` can't cross integrity levels → UIA Invoke or UIAccess for elevated targets.
