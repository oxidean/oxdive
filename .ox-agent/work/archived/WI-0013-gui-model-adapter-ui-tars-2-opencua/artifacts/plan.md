# WI-0013 plan — staged implementation

## S1 — dsl.rs parser + coord math (pure, fully testable)
- `provider/guimodel/dsl.rs`: parse Thought/Action text → ops;
  Action-table per spec; coord forms (point/box/paren → center);
  unescape content; `DslError` on unknown/malformed.
- `scale_point(pt, img_w, disp_w)` helper.
- Tests: full op table, coord forms, escapes, unknown op rejects,
  scale math. ~6-8 unit tests, no I/O.

## S2 — session + transport wiring (wiremock-verified)
- `compat::{wire,sse}` → `pub(crate)`; `guimodel/mod.rs`:
  GuiModelProvider/GuiModelCfg/GuiModelSession; doubao system template;
  frame resize to `image_max_w` + data-url part; synthetic result text;
  corrective retry; step cap + repeat guard; terminal-op mapping;
  steer/cancel/take_events.
- main.rs dispatch arm `"gui-model"`.
- Tests: wiremock scripted turns (Thought/Action → ActionBatch,
  finished→Done, call_user→Paused, retry×2→Error, repeat×3→Done,
  results fed back, img part present, steer text lands).

## S3 — gates + docs
- fmt, clippy -D warnings, workspace tests, deny, doc, windows check;
  spec ACs marked; commit.
