# WI-0024 ship notes — halt chord during blocking review

## Release note
Esc×2 now halts even while a review/ask prompt is parked — previously
the chord waited unread until the user answered. Non-halt input events
arriving mid-review are stashed and replayed, never eaten.

## Rollout evidence
- review_or_halt/ask_or_halt biased-select helpers; ConsoleSink stdin
  via spawn_blocking; shared halt() body.
- Tests: parked-review preemption, stash+ordering, gate/cancel asserts.
- Workspace green; clippy/deny/fmt clean.

## Rollback
Revert the two WI-0024 commits — restores preemption-less reviews.
