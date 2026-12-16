# Brainstorm: takeover detection — where the user-activity signal lives

The substrate gap: `Hotkey` emits matched chords only. Takeover needs
"user is providing input" — while suppressing the agent's own
synthesized events (enigo/XTest events appear on the same bus).

## Options

**A. New `UserActivity` leg + `Computer::activity_events()`** — a
fourth leg trait beside Capture/Input/Hotkey/Ax; X11 impl shares the
rdev listener; portal/Wayland impl = `None`.
- + Clean contract: caps-honest (`activity: bool`), legs stay single-
  purpose, hermetic-testable tracker separate from chord logic.
- − Second rdev stream — or refactor: one listener, two consumers
  (chords + activity). rdev::listen is one OS thread per call; two
  listeners = two global hooks. Prefer one listener fanning out.

**B. Extend `Hotkey` leg into a general `InputEvents` leg** — same
rdev listener emits `HotkeyEvent` (chords) AND `ActivityEvent`
(any non-agent input); rename the leg.
- + One OS hook, one thread — the honest implementation.
- − Leg name drifts from its contract; "hotkey" doing activity
  detection is a lie reviewers must un-learn.

**C. Activity inside `Input` leg** — the leg that *synthesizes* also
*observes*, and can self-suppress trivially.
- + Suppression is trivially correct — the leg knows exactly what it
  sent and when.
- − Conflates synthesis with observation; Input legs exist on backends
  where a listener may not (portal has no listener at all).

## Suppression design (common to all)

Input leg records `(timestamp, event-kind)` per synthesized event into
a shared ring buffer (`ActuationLog`); activity detector drops raw
events matching a recent synthesized entry within a tolerance window
(~50 ms). Unmatched raw events = user input → `Takeover` signal.
Hermetic: feed synthetic rdev events + fake log, assert suppression.

## Wayland story

No raw listening exists. Options: pointer-position polling (cheap,
catches mouse takeover but not typing), or caps-honest
`takeover: false`. Recommend: `ComputerCaps` gains no new flag —
activity leg absence IS the cap; session loop degrades to "pause on
Esc" only. Pointer-poll deferrable to a later WI.

## Recommendation

**B + rename**: generalize `Hotkey` → `InputEvents` leg emitting
`InputEvent::{Chord(id), Activity}` over one rdev listener — honest
naming, one hook, suppression via `ActuationLog` shared with the
X11 `Input` leg.
