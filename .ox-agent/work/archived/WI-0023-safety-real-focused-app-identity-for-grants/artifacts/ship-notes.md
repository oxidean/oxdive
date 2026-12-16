# WI-0023 ship notes — real focused-app identity for grants

## Release note
Session grants are now keyed on the real focused application
(AT-SPI accessible name / UIA process image name / macOS app name),
replacing the hardcoded `"desktop"` bucket. When no identity is
determinable the approval executes once and records no durable
grant — strictly safer than the old global bucket.

## Rollout evidence
- `Computer::focused_app()` contract; AT-SPI shares WI-0021's
  two-tier focus locator, UIA maps pid→image name on its worker,
  macOS reads the focused app element name.
- Session loop + MCP path both migrated; queries run only when held
  actions exist.
- Tests: grant scoping (firefox≠terminal), approve-once, MCP elicit
  path with real identity via `FakeComputer::set_focused_app`.
- Workspace 289 tests green; clippy/fmt/deny/xwin clean; WSLg live
  degrade verified.

## Rollback
Revert `3cd460d` + `61d67df` — restores the single-bucket grant
semantics. No persistent state to migrate.
