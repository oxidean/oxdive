# Decision: macOS focus via `focused_app` + element-state walk

Status: accepted 2026-12-16 (WI-0021 brainstorming).

## Decision

The xa11y leg resolves focus as: `provider.focused_app()` → app segment;
then scan the focused app's subtree for `ElementData.states.focused`
(if `find_elements`/`get_children` populate states) → parent-chain for
intermediate segments. States unpopulated → path stops at app.

## Rationale

- Stays inside xa11y's exception-safe surface — no new ObjC/FFI.
- Structural degrade: element tier simply shortens the prefix.

## Rejected

- Direct `AXFocusedUIElement` attr walk — needs unsafe FFI xa11y already
  wraps privately; only revisited if states prove unpopulated at impl.

## Risks

- `states.focused` population is unverified until a granted Mac runs it
  — CI can't grant TCC; degrade keeps the contract honest in the
  meantime.
