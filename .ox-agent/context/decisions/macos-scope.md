# Decision: macOS floor + leg-optional scope

Status: accepted 2026-12-16 (WI-0014 brainstorming).

## Decision

- **Floor: macOS 14 Sonoma.** ScreenCaptureKit (our only capture path —
  `CGDisplayCreateImage` died in macOS 26) wants 14+ ergonomics; CI's
  `macos-latest` is 15+. Documented in tech-stack.md.
- **All legs optional, caps-false degrade** — Input Monitoring ungranted
  drops the InputEvents leg to empty-stream (bar buttons still work);
  Screen Recording off drops capture; Accessibility off drops input+AX.
  `MacComputer::new` never fails on a partial-grant state.
- **No integrity-level concept** — macOS has no uiAccess analog; the
  only boundary is TCC.

## Rationale

- Consistent with the legs-optional architecture (WI-2/11); a
  partially-granted Mac is the *common* case — hard-fail would be the
  wart, not the edge.

## Rejected

- Hard-fail construction on missing grants — kills sessions over one
  missing permission.

## Risks

- Three independent grants → combinatorial caps states; mitigated by
  the `probe()` grant-triple surface for UI rendering.
