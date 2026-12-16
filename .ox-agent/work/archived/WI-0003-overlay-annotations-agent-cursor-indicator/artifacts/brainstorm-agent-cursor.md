# Brainstorm — agent cursor indicator

## Question
How to show "where the agent is acting": follow the real pointer, or render a
virtual agent cursor decoupled from it.

## Context
- enigo moves the **real** OS pointer — the user literally sees their cursor
  move (SkyDive has its own distinct cursor because it's a remote agent).
- `rdev` listener (WI-5 `InputEvents`) already reports raw user activity;
  mouse-move events give real-pointer position — though we deliberately do
  NOT classify moves for suppression, we can read them.
- `PointerEmphasis` exists as a transient pulse at a target.

## Options

### A. Real-pointer-follow indicator (recommended)
- Overlay draws a distinct ring/badge at the real pointer position whenever
  the executor is actuating (a "agent active" glow). Position updates come
  from the actuation targets themselves (executor already knows where it
  clicks) — cheap and always right; rdev moves as optional refinement.
- Pros: honest — the indicator never disagrees with the real cursor (they'd
  be adjacent, never two cursors fighting); no fake second pointer confusing
  whose click is whose; no extra permission/listener strictly required.
- Cons: less "SkyDive-y" — no separate roaming cursor; indicator only
  visible during/around actions, not free-roaming.

### B. Virtual agent cursor
- Overlay renders its own cursor sprite that animates between action
  targets, while the real pointer also moves underneath it.
- Pros: visually closer to SkyDive; can linger/point during thinking.
- Cons: two pointers on screen = ambiguity whose cursor clicks; must stay
  pixel-perfect synced with real actuation or it lies; purely cosmetic cost.

### C. Both (virtual cursor + real indicator)
- Combine B's sprite with A's ground truth.
- Cons: worst ambiguity; not justified.

## Recommendation
A — indicator bound to the real pointer during actuation. Honesty beats
cosmetic parity: users must always know which cursor is theirs. Revisit if
user testing shows people can't tell when the agent is active.
