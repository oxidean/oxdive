# Decision: construction-time TCC preflight, caps-false degrade

Status: accepted 2026-12-16 (WI-0014 brainstorming).

## Decision

Each macOS leg probes its TCC grant at construction and reports
capability honestly; `MacComputer::probe()` returns a grant triple
`{screen_recording, accessibility, input_monitoring}` for the
session view / WI-15 onboarding:

- `MacCapture` — `core_graphics::access::ScreenCaptureAccess::preflight()`.
- `MacAx` / `MacInput` — `xa11y` `Provider::new()` error =
  `AXIsProcessTrusted` false (CGEvent posts need the same grant).
- `RdevInputEvents` — CGEventTap creation failure at spawn →
  events-leg reports empty-stream + status note, bar stays functional.

## Rationale

- CGEvent fails *silently* without Accessibility — lazy probing would let
  the agent believe it clicked. Construction-time is the only honest spot.
- Matches the legs-optional + caps architecture shipped in WI-2/11.

## Rejected

- Lazy per-action probing — silent-fail footgun.
- Auto-request at startup — prompting belongs to WI-15's deliberate
  onboarding UX, not substrate construction.

## Risks

- Grants bind to code signature — dev builds re-prompt; WI-15 signing
  mitigates, docs note the workflow.
