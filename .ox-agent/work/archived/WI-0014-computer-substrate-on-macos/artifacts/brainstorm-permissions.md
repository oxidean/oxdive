# Option analysis — TCC permission model

macOS has three independent TCC grants oxdive needs: Screen Recording (capture),
Accessibility (input injection + AX tree), Input Monitoring (CGEventTap hotkey/activity).

## A. Construction-time preflight per leg (recommended)
Each leg probes at `new()` and reports `caps` honestly:
- `MacCapture`: `core_graphics::access::ScreenCaptureAccess::preflight()` →
  `caps.capture=false` without it.
- `MacAx`/`MacInput`: `xa11y-macos` `Provider::new()` error = AXIsProcessTrusted false →
  `caps.ax=false`, `caps.input_*=false` (CGEvent posts silently no-op — same grant).
- `RdevInputEvents`: CGEventTap creation failure at listener spawn → `events()` returns an
  empty-stream leg + a status note.
- `MacComputer::capabilities()` aggregates; `computer.probe()` surfaces per-grant state so
  the bar can render a "permissions" hint (WI-15's walkthrough consumes the same surface).

- Pros: honest caps, no silent-fail footguns, matches WI-2/11 pattern (legs optional,
  caps reported); each probe is cheap/idempotent.
- Cons: three probes at startup (all cheap: preflight is a syscall, trusted-check is a
  function, tap-creation is one attempt).

## B. Lazy probing (error on first use)
- Cons: CGEvent silent-fail makes this actively dangerous — the agent thinks it clicked;
  defeats the whole caps model. Rejected.

## C. Preflight + request-at-startup (`CGRequestScreenCaptureAccess`,
`AXIsProcessTrustedWithOptions` prompt)
- Pros: one-shot onboarding.
- Cons: prompts belong to WI-15's onboarding UX (deliberate walkthrough, branded request),
  not substrate construction; auto-prompting at startup is the wart we're avoiding.

## Decision
**A** — construct → probe → caps-false degrade. `probe()` returns a
`{screen_recording, accessibility, input_monitoring}` triple the session view can render.
