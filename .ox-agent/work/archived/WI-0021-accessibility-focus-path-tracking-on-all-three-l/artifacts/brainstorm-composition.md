# Brainstorm — query composition: inside tree() vs separate pass

Where does the focus query run?

## Option A — inside tree(), post-walk (recommended)

`tree()` completes its normal walk, then runs the platform focus query
and attaches `focus_path`. One async method stays the unit of work.

- Failure isolation is trivial: `focus_path = query().await.ok()`
  — query error never fails the tree (WI-0018 degrade contract).
- No trait surface change; each leg owns its mechanics.
- Cost: query runs even when callers don't need focus — but all three
  consumers (model obs, WI-0023 grants, future guide mode) want it, and
  the queries are bounded.

## Option B — fold into the walk

Mark nodes as the walk encounters focused state. Zero extra traversal —
but AT-SPI can't afford per-node state calls (brainstorm-atspi), and UIA
would need element-identity matching (focused element vs walked proxies
aren't comparable without `IUIAutomation::CompareElements`), adding a
per-node compare call — same cost trap.

## Option C — separate Ax trait method `focus()`

`async fn focus_path(&self) -> Result<Vec<String>>` — callers choose.

- Cleanest cost control, but splits "the AX snapshot" into two calls the
  session loop must orchestrate; `Observation.ax` would need a second
  field or a merged shape anyway — pays a trait-wide refactor to save
  bounded IPC.

## Resolution direction

**A** — post-walk attach inside `tree()`, fail-safe to `None`.
