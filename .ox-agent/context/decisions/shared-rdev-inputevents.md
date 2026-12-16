# Decision: extract `RdevInputEvents` into a shared cross-OS module

Status: accepted 2026-12-15 (WI-0011 brainstorming; refines the
`takeover-detection` ADR — the same listener now serves Linux + Windows).

## Decision

Move the rdev-listener leg (`RdevInputEvents`: `listen(cb)` →
`Chord` + `Activity` events, `ChordTracker`, `ActuationLog` echo
suppression) out of `computer/linux/x11.rs` into a platform-agnostic
`computer/rdev_events.rs`. Both the X11 leg and the Windows leg
construct it; chord ids stay defined once.

## Rationale

- rdev's Windows LL hooks do NOT expose `LLKHF_INJECTED` — synthesized
  `SendInput` echoes are indistinguishable from user input. The
  suppress-before-track ordering from WI-0005 is the designed answer and
  must be identical on both OSes.
- Duplicating the tracker means two chord tables and two suppression
  implementations to keep in sync — on the exact code path that prevents
  the agent tripping its own Esc×2 kill chord.

## Rejected alternatives

- Parallel `WinInputEvents` copy — drift risk on safety-critical code.
- Direct `windows-rs` LL hook with `LLKHF_INJECTED`/`dwExtraInfo`
  tagging — strictly better signal, but ~300 lines of unsafe + a
  pump thread; kept as the documented escape hatch if tagged-event
  filtering ever becomes necessary.

## Risks

- Touches shipped Linux code — mitigated by the move being a pure
  relocation; the existing listener tests must stay green.
