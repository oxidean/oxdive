# Plan — WI-0019: perception actions return real data

Stages are dependency-ordered; each ends with a green gate sweep.

## S1 — core payload types

- `crates/oxdive-core/src/computer.rs`: `OutcomeData` enum
  (Frame/Point/Text); `Outcome.data: Option<OutcomeData>`; `Frame`
  gains the serialize/json-schema derive set.
- `crates/oxdive-core/src/provider.rs`: `TurnResult.data`.
- Fix literal constructions (fake.rs, tests, guimodel helper).
- Gate: `cargo check --workspace` + `cargo test -p oxdive-core`.

## S2 — substrate interception (linux first; mac/win mirror)

- `computer/linux/mod.rs` `act()`: `CursorPosition` →
  `input.pointer_pos()` → Point datum / `ok:false` "pointer position
  unavailable" (None or absent leg); `Screenshot` →
  `capture.frame(primary)` → Frame datum / `ok:false` "capture
  unavailable". `Wait` gains "waited {ms}ms" summary via outcome
  summary plumbing (outcome() helper signature update for data).
- `enigo_input.rs`: remove the CursorPosition no-op arm (unreachable
  once intercepted — leave Wait/Screenshot arm harmless? NO: remove
  CursorPosition+Screenshot from the enigo no-op so a misroute fails
  loudly as Unsupported).
- Mirror arms in `windows/mod.rs`, `macos/mod.rs` (same legs/traits).
- Gate: linux degrade_tests-style AC1/AC2/AC5 tests.

## S3 — session + compat serialization

- `session.rs`: TurnResult build copies `outcome.data`.
- `provider/compat/mod.rs` tool-result builder: Frame → image part
  (BatchedTools) / text note (JsonPrompt); Point → `{x,y}` text;
  Text → passthrough.
- Gate: AC3/AC4 tests + full `cargo test -p oxdive`.

## S4 — gates + live check

- fmt/clippy/deny/doc/workspace-check; AC6 live WSLg+Ninfer run.
