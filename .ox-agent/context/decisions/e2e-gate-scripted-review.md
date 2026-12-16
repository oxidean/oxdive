# Decision: e2e gate coverage uses a scripted decision-sequence UiSink

Status: accepted 2026-12-16 (WI-0030 brainstorming).

## Decision

The testkit `UiSink::review` pops scripted bool decisions from a queue
and journals every `ReviewRequest` it is shown (action class, target,
reason). E2e scripts assert on the journal — including that a
consequential action was held *before* it executed — and cover
deny-then-approve sequences.

## Rationale

- Asserting *what was asked* proves the gate held the batch; a blanket
  `true` conflates "gate asked" with "gate passed" and can't detect a
  gate that never fires.
- Deterministic — no timing races against the executor.

## Rejected alternatives

- Auto-approve sink — loses the load-bearing assertion this suite
  exists for.
- `Grant`-based pre-authorization — bypasses the review path; wrong
  layer for e2e coverage.
