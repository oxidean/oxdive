# ADR — focused-app identity contract for grants

## Status
Accepted — WI-0023 brainstorm A.

## Context
`session.rs:449` fed `GateRunner::process`/`approve` the literal
`"desktop"`, collapsing all app-scoped grants into one bucket.

## Decision
Add `Computer::focused_app() -> Option<String>` — one impl per leg,
default `None` where no source exists. The session loop refreshes it
at *decision time* (per GateRunner::process call and the permission
path), not per observation — grants approve the focus at the moment
of review.

## Consequences
- AT-SPI: inside the existing two-tier focus query — the focused
  app's accessible `name` is read from the app that yields the
  `State::Focused` collection match.
- UIA: `CurrentProcessId` → process name.
- macOS: `focused_app()` element name.
- Wayland portal leg / unknown: `None` → `*` semantics (see
  focused-app-degrade ADR).
