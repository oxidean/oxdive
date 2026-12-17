# WI-0013 spec — GUI-model adapter (UI-TARS-2, OpenCUA)

## Goal
New `provider_id == "gui-model"` provider: a vision-language-action
model (UI-TARS-2, UI-TARS-1.5, OpenCUA) served over OpenAI-compatible
chat completions drives sessions — screenshot per turn, text action
DSL parsed into `ActionBatch`, terminal ops mapped to session events.

Decisions: `context/decisions/gui-model-session-shape.md`,
`gui-model-dsl-coord-space.md`.

## Contract 1 — module + dispatch
- `provider/guimodel/mod.rs` fills the existing WI-0013 stub
  (`provider/mod.rs:17`); `pub mod guimodel` already declared.
- `GuiModelProvider` struct + `GuiModelCfg` resolved from
  `SessionCfg`: `model` (required-ish, default "ui-tars-1.5-7b"),
  `base_url` (default `http://localhost:8000/v1`), extras:
  `gui_model.template` (default `doubao`), `gui_model.max_steps`
  (default 50), `gui_model.image_max_w` (default 1000),
  `gui_model.api_key_env` (default unset → no auth header).
- main.rs match arm `"gui-model" => Box::new(provider::guimodel::GuiModelProvider)`
  after the openai-compat arm.
- Reuses `provider::compat::{wire, sse}` — those modules stay private
  to compat today; scope change: make them `pub(crate)` inside compat
  (no API change, sibling import only).

## Contract 2 — dsl.rs (strict parser → Action)
- Input: assistant text containing `Thought:` + `Action:` blocks.
  Thought text → `Event::Chunk`; Action block → ops list.
- Supported ops → Action:
  `click(point)`→Pointer left_click; `left_double`→double;
  `right_single`→right; `drag(start_point,end_point)`→Drag;
  `hotkey(key)`→Key combo (space→+, lowercase enforced);
  `type(content)`→Type (\n → Enter); `scroll(point,direction)`→Scroll;
  `wait()`→Wait(5000).
- Coords: `<point>x y</point>`, `(x,y)`, `[x1,y1,x2,y2]` (→center).
  Scaled by `display_w / sent_image_w` — sent image is the frame
  resized to `image_max_w` (aspect kept); parser returns model-space
  points, session applies the scale with the actual sent dims.
- Terminal: `finished(content)`→Done{summary:content| "done"};
  `call_user()`→Chunk "🙋 agent asks for help" + Status(Paused).
- Unknown ops / bad coords / no Action block → `DslError` (drives
  corrective path, never a guessed Action).

## Contract 3 — session loop
- `GuiModelSession`: user msg = instruction + frame (data-url,
  resized); SYSTEM = COMPUTER_USE_DOUBAO with `{instruction}` +
  `{language: English}`; history = text Thought/Action turns +
  synthetic result lines "last action: ok|failed — summary".
- Turn flow: prompt → POST → parse → multi-action lines → one
  ActionBatch (order preserved) → next turn consumes
  `Prompt.observation` + `results` text.
- Retry once on DslError via corrective user msg ("output exactly one
  Action: op(...)") → second fail = `Event::Error`.
- Step cap `max_steps` → `Event::Done{"step cap reached"}`. Repeat
  guard: identical action+coords 3× consecutively → Done("stuck
  repeating action").
- steer(): text → next-turn user msg "user steers: {t}".
  cancel(): status → Done. take_events: once.
- Session requests `vision` regardless of cfg (forced per ADR).

## Out of scope
Real local inference (candle/ort), mobile ops, OpenCUA-specific
dialect (template seam only), multi-monitor grounding beyond primary.

## Acceptance criteria
- [x] 1. `dsl.rs` parses full doubao action space incl. point/box/paren
      coord forms + escapes; unknown op → error.
- [x] 2. Coord scale: point × display_w/image_w lands right pixel
      (unit test, e.g. 500,500 @1000w → center of 1920 display).
- [x] 3. Session turn: wiremock chat endpoint → scripted
      Thought/Action text → ActionBatch with right variants + coords.
- [x] 4. finished → Done{summary}; call_user → Chunk + Status(Paused);
      wait → Wait(5000).
- [x] 5. Unparseable → corrective retry once → second fail →
      Event::Error (wiremock script asserts both posts).
- [x] 6. Repeat-guard: same click coords ×3 → Done; max_steps bounds.
- [x] 7. `--provider gui-model` end-to-end against wiremock: prompt →
      frame img part present + batch emitted + results fed back.
- [x] 8. Full gate sweep: fmt, clippy `-D warnings`, workspace tests,
      deny, doc, oxkite-core windows check.
