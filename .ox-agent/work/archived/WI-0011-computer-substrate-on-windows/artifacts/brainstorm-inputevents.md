# Brainstorm — InputEvents leg on Windows: share the tracker?

WI-0005's takeover-detection design: one listener emits `Chord` +
`Activity`; `ActuationLog` suppresses synthesized echoes BEFORE the
`ChordTracker`. rdev's Windows backend exposes the same `listen(cb)` API
but — confirmed in source — does NOT surface `LLKHF_INJECTED`, so injected
SendInput echoes arrive indistinguishable from real input.

## Option A: extract `RdevInputEvents` into a shared module (recommended)

`computer/rdev_events.rs` — platform-agnostic rdev listener + ChordTracker
+ activity classifier + ActuationLog suppression; linux and windows legs
both construct it.

- Pros: one tested impl; the injection-blindness hazard is identical on
  both OSes so the shared design IS the answer; chords stay defined once
  (summon/Esc×2/voice ids 0/1/2).
- Cons: small refactor of `linux/x11.rs` (moves code out, Linux tests must
  still pass — low risk).

## Option B: parallel `WinInputEvents` copy-paste

Duplicate the tracker/listener in `windows/`.

- Pros: zero touch to shipped Linux code.
- Cons: two chord tables to keep in sync; the injected-echo suppression
  would have to be re-implemented and re-tested — drift risk on the exact
  code path that prevents the agent from tripping its own kill chord.

## Option C: direct `windows-rs` LL hook impl

Skip rdev on Windows; implement `WH_KEYBOARD_LL` ourselves with
`LLKHF_INJECTED` + `dwExtraInfo` tagging for bulletproof self-event
filtering.

- Pros: the cleanest possible signal (can tag OUR events, not just guess).
- Cons: ~300 lines of unsafe hook code + a message-pump thread; duplicates
  rdev maintenance burden; ActuationLog suppression still needed anyway
  (other injectors exist).

## Recommendation

Option A now (shared `RdevInputEvents`); Option C is the documented future
escape hatch if tagged-event filtering ever becomes necessary.
