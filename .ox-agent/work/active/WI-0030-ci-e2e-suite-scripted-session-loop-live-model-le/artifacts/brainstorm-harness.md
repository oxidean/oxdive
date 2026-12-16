# Option cluster — scripted-session harness home

## A. In-crate `#[cfg(test)] pub(crate) mod testkit` (RECOMMENDED)
Extract `ScriptedSession`, `Journal`, `UiJournal`, scripted `UiSink` into
`crates/oxdive/src/testkit.rs`, imported by session tests and the new e2e
module alike.

- +: zero public API surface; crate-private; mirrors how `fake::{FakeComputer,
  FakeOverlay}` already serves core's tests but stays out of the shipped lib
- +: existing session tests keep working with a one-line import change
- -: bin-crate only — `oxdive-core` can't consume it (doesn't need to)

## B. `oxdive-core::fake` — public test-support API
Move `ScriptedSession` next to `FakeComputer`/`FakeOverlay` in core.

- +: available to any future crate
- -: makes test machinery a *public, versioned* API — semver liability for
  zero consumers; `Session` itself lives in core but the loop is in the bin
- -: testmod types reference UiSink/ReviewRequest defined in the bin crate —
  a core move drags or duplicates those types upward

## C. Leave in session.rs tests + duplicate per e2e file
- -: two copies of journalling machinery drift immediately
- -: e2e file can't reach `#[cfg(test)] mod tests` internals anyway

Open question: whether `testkit` also hosts the auto-approving `UiSink` or
the e2e defines its own (probably testkit — deny-path tests will reuse it).
