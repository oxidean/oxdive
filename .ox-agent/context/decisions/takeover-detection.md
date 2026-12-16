# Decision: takeover detection via `InputEvents` leg + `ActuationLog`

Status: accepted 2026-12-15 (WI-0005 brainstorming).
Options analysis: `work/active/WI-0005-*/artifacts/brainstorm-takeover-signal.md`.

## Decision

- The `Hotkey` leg generalizes to **`InputEvents`** — one OS listener
  (rdev on X11) emitting `InputEvent::{Chord(u32), Activity}`; chords
  keep their ids, `Activity` marks user input not attributable to the
  agent.
- **Suppression via `ActuationLog`**: the `Input` leg records
  `(instant, kind)` per synthesized event into a shared ring buffer;
  the detector drops raw events matching a recent synthesized entry
  within a ~50 ms window. Unmatched events = user input.
- `Activity` events coalesce under backpressure (droppable class,
  like `Frame`); `Chord` events are sacred.
- Wayland has **no raw-input listening** — the leg is `None` there and
  session UX degrades honestly (Esc still works; no takeover pause).
  Pointer-position polling is deferred.
- Takeover semantics: activity during `Acting` → session `Paused`;
  the agent resumes when input goes quiet (debounce) — SkyDive's
  "retakes the pointer when you stop".

## Rationale

- One rdev listener, one OS hook — two listeners (chords + activity)
  means two global hooks on the same bus.
- `InputEvents` names what it is; keeping it called `Hotkey` lies about
  the contract.
- Actuation-log suppression is the only reliable discriminator — XTest
  events are indistinguishable from real input at the X level.
- Honest-degradation precedent (WI-0002): absent leg = feature off,
  never faked.

## Rejected alternatives

- Separate `UserActivity` leg — second global hook for the same stream.
- Activity inside `Input` leg — conflates synthesis with observation;
  portal Input legs exist with no listener at all.
- Wayland pointer-poll now — catches mouse takeover but not typing;
  half a feature pretending to be whole.

## Risks accepted

- Suppression is heuristic — a very fast user could be masked inside
  the 50 ms window; acceptable (window tunable, fail direction is
  *toward* pausing on unmatched events).
