# Decision: scripted-session harness lives in an in-crate `#[cfg(test)]` testkit

Status: accepted 2026-12-16 (WI-0030 brainstorming).

## Decision

Extract `ScriptedSession`, `Journal`, `UiJournal`, and the scripted
`UiSink` from `session.rs`'s test module into
`crates/oxdive/src/testkit.rs` as `#[cfg(test)] pub(crate) mod testkit`.
Session-loop tests and the new `e2e` module import from it; nothing
crosses the crate boundary.

## Rationale

- The types the harness journals (`UiSink`, `ReviewRequest`, `Prompt`)
  live in the bin crate — moving the harness down into `oxdive-core`
  would drag those types upward or duplicate them.
- `cfg(test)` keeps test machinery out of the shipped artifact with no
  feature flags or public-API surface.

## Rejected alternatives

- `oxdive-core::fake` promotion — makes test doubles a versioned public
  API for zero external consumers; wrong direction for the type deps.
- Per-file duplication — journalling machinery drifts immediately.
