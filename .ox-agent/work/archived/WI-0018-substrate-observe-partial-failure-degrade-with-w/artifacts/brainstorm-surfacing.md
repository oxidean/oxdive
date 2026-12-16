# Brainstorm — surfacing + dedupe policy

## Question

Capture fails EVERY turn on a dead leg (WSLg xcb — it never
recovers). Warn-on-every-turn spams the UI + journal; warn-once
hides recovery. What's the policy?

## Options

**A. Consecutive-identical dedupe (recommended)** — the loop keeps
`last_warnings: Vec<String>`; `ui.warn()` fires only when the set
*changes* (new warning appears or one clears). A cleared warning
emits a quiet `capture recovered`-style chunk. Implementation:
3-line compare at the two observe() call sites (session.rs:262,
:526).

*Pros:* dead-leg spam → exactly one warning; transient flap →
visible on each transition; recovery is signal, not silence.
*Cons:* a warning alternating each turn still warns each turn —
honest flapping, arguably correct.

**B. Warn-once-per-session** — rejected: a cleared failure produces
no signal and a later *different* failure is invisible.

**C. Warn every turn** — rejected: WSLg spam proves it wrong.

## Provider-side

Warnings serialize inside Observation → the model sees whatever the
turn's real state is, dedupe-free (the model handles repetition
fine — it's one line in its context).

## Recommendation

A — dedupe on set-change at the loop; free-form pass-through to the
provider.
