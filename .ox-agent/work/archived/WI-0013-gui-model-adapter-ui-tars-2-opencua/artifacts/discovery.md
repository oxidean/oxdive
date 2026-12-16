# WI-0013 discovery — GUI-model adapter (UI-TARS-2, OpenCUA)

## Intent (PLAN.md)
Local-speed provider path: run a vision-language-action (VLA) GUI
model instead of a chat LLM — the model sees screenshots + task and
emits raw GUI actions every turn. `SessionCfg.provider_id` already
lists `"gui-model"` as a planned adapter id
(`crates/oxdive-core/src/provider.rs:14`).

## How GUI models differ from chat providers
- No tool_calls. UI-TARS emits text: `Thought: …` + `Action: …` in a
  function-call DSL — `click(point='<point>x1 y1</point>')`,
  `left_double`, `right_single`, `drag(start_point, end_point)`,
  `hotkey(key='ctrl c')`, `type(content='…\n')`, `scroll(point,
  direction)`, `wait()`, `finished(content='…')`, `call_user()`
  (bytedance/UI-TARS `prompt.py` COMPUTER_USE_DOUBAO).
- One action per turn (occasionally multi-action lines) — the model
  must observe a fresh screenshot EVERY turn; it cannot batch-plan.
- Coordinates: `<point>x y</point>` / `(x,y)` / `[x1,y1,x2,y2]` box
  variants across model versions; UI-TARS-1.5/2 output in pixel space
  of the (resized) screenshot → must map back to display coords.
- Serving: vLLM / ollama / LM Studio / HF-endpoint as
  OpenAI-compatible chat completions with `image_url` — same wire
  shape as compat (model in `model`, base in `base_url`).

## Existing surface to reuse
- `provider/compat`: full OpenAI-compatible transport — `wire.rs`
  (ChatMessage, Part::image data-url), `sse.rs`, `history.rs`,
  `user_message` already injects `obs.frame` as image parts when
  `vision` extra is true (compat/mod.rs:445-462).
- `tools.rs` stays unused — gui-model sends NO tool defs; assistant
  text is parsed by a new `dsl.rs` → `Vec<Action>` → `ActionBatch`.
- `Prompt.observation` + `vision` flag already force a frame each
  turn — the natural fit. `TurnResult.call_id` is synthetic for
  gui-model (no real ids — "dsl-N").
- `Event::Done` ← `finished(content)`, `Event::Chunk` ← `Thought:`,
  `call_user` → steer-in reversed (warn/ask? brainstorm item),
  parse-fail → corrective retry like jsonprompt's.

## New pieces (the actual WI scope)
- `provider/gui_model/` — thin session reusing compat transport:
  SYSTEM = COMPUTER_USE_DOUBAO template (instruction + language),
  user msg = screenshot + step count, history = Thought/Action text.
- `dsl.rs` — parse `Action:` block → Action variants; coordinate
  normalization (model-space → display space via `Observation.displays`
  + frame scale); multi-line multi-action support; strict errors.
- Coord-space resolution: box center for `[x1,y1,x2,y2]`, point for
  `<point>`, scale factor = frame_w / model_w (resize policy needed —
  models are trained on fixed widths, e.g. 1000/1440px).
- Extra keys: `gui_model.template` (uitars|uitars2|opencua),
  `gui_model.max_steps`, `gui_model.image_max_w`.

## Open questions → brainstorm
- Retry/disposition on unparseable Action (one corrective like
  jsonprompt? hard-fail?), step cap + loops (repeat-action guard),
  call_user mapping, OpenCUA output dialect differences (its AgentNet
  format ≠ doubao DSL — second template).
