# Decision: focus query attaches post-walk inside `tree()`

Status: accepted 2026-12-16 (WI-0021 brainstorming).

## Decision

Each leg's `tree()` runs its normal walk, then performs the platform
focus query and attaches the result: `focus_path = query().await.ok()`.
Query failure degrades to `None` — it never fails the tree (WI-0018
degrade contract).

## Rationale

- No trait surface change; each leg owns its mechanics.
- One snapshot call stays one unit of work for every consumer.
- Focus cost is bounded (see atspi-focus-strategy) — always-on is
  affordable and all consumers want it.

## Rejected

- Fold into the walk — per-node state/compare calls are the AT-SPI/UIA
  cost trap.
- Separate `Ax::focus_path()` method — splits the snapshot across calls
  the session loop must orchestrate, for bounded savings.

## Risks

- Query runs even when unfocused sessions don't need it — bounded cost,
  accepted.
