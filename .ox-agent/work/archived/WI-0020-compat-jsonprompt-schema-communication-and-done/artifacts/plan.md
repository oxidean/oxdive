# Plan — WI-0020: JsonPrompt schema + done ergonomics

## S1 — ACTION_VARIANTS + done tolerance (core)

- `action.rs`: `pub const ACTION_VARIANTS: &str` (compact variant
  enumeration + target note); `Action::Done.summary` gets
  `#[serde(default)]`. Completeness test — every serde tag appears.
- `tools.rs`: `DoneToolArgs.summary` `#[serde(default)]`.
- AC1/AC3/AC4 tests.

## S2 — addendum + unknown feedback

- `JSON_MODE_ADDENDUM` gains `ACTION_VARIANTS` + target note (AC2
  string assert).
- Verify Unknown corrective names the rejected variant; patch if
  generic (AC5).

## S3 — gates + live

- fmt/clippy/test/deny/doc; AC6 pinned-JsonPrompt live run.
