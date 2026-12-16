# Option cluster — satisfying the safety gate in e2e

The loop's gate emits `Event::Permission` / review requests that reach
`UiSink::review(&ReviewRequest) -> bool`. A consequential action (pointer
move) must not execute without one — that's the point of the test.

## A. Scripted decision sequence sink (RECOMMENDED)
`UiSink` impl whose `review` pops scripted decisions from a queue and
journals the `ReviewRequest` it was shown.

- +: e2e can assert *what was asked* (action class, target) not just that
  something was approved — proves the gate held the batch pre-actuation
- +: deny-path scenario costs nothing extra (script `false` then `true`)
- +: deterministic; no timing races
- -: slightly more code than a blanket `true`

## B. Auto-approve sink (`review → true`)
- +: simplest
- -: conflates "gate asked" with "gate passed" — a broken gate that never
  asks also passes; loses the strongest assertion this suite exists for

## C. `Grant`-based pre-authorization
- +: exercises grants
- -: bypasses the review path entirely — wrong layer for this WI's goal

Recommendation: A — the ReviewRequest journal is the load-bearing assert.
