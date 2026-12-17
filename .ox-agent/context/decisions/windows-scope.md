# Decision: WI-0011 ships substrate + Windows bar/overlay parity

Status: accepted 2026-12-15 (WI-0011 brainstorming).

## Decision

WI-0011 lands the four substrate legs (capture/input/input-events/Ax)
**and** un-gates `run`, `bar`, overlay, and session-shell code paths for
Windows. `oxkite.exe` must build and function on the host.

## Rationale

- A substrate-only port leaves the binary `cfg(not(linux))` → stub —
  unverifiable and un-runnable; "testable via host" (the WI intent)
  requires a working binary.
- `gpui_platform_windows` is verified: `WindowKind::PopUp` gives
  topmost unmanaged popups and `Transparent` backgrounds — the delta
  is cfg-gate widening plus the click-through helper, not new UI work.
- The vertical slice (hotkey → bar → prompt → loop → actuation) is the
  product; shipping a Windows port that can't start the bar isn't a port.

## Rejected alternatives

- Substrate-only, bar/overlay later — defers the riskiest integration
  (GPUI Windows behavior) and ships something unverifiable.
- Compile-only parity — can't smoke the legs.

## Risks

- Diff is larger than legs alone; mitigated by the legs being
  mechanically parallel to the Linux ones and the UI delta being
  mostly `#[cfg]` changes.
