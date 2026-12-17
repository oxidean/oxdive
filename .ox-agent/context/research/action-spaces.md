# Reference: computer-use action spaces (prior art for the canonical schema)

Purpose: inputs to oxkite's canonical action schema (WI-0001). Every provider
adapter translates between its native action surface and this schema; the
executor consumes only the canonical form.

## Provider action surfaces

| Surface | Shape | Action set (as documented) | Notes |
|---|---|---|---|
| OpenAI `computer` tool (Responses API, GA) | `computer_call` items carrying batched `actions[]`; `environment: "windows\|mac\|linux\|browser"` | click, double_click, drag, keypress, move, scroll, type, wait, screenshot | Client executes, returns screenshot output item. Access historically tier-gated. |
| Anthropic `computer_toolset_20260801` | member tools invoked as `tool_use`/`tool_result` blocks | ~17 member tools around click/button variants, mouse move/drag/down/up, key/hold_key, type, scroll, wait, screenshot/region, cursor_position | Closest to our canonical granularity; coordinate-based with AX-free prompting. |
| OSWorld eval space | pyautogui-style Python statements | moveTo/click/doubleClick/rightClick/dragTo/typewrite/press/hotkey/scroll + WAIT/FAIL/DONE sentinels | The de-facto eval contract; our `done`/control actions mirror it. |
| UI-TARS-2 / OpenCUA / ShowUI / SeeClick | model-native tuples or pyautogui-ish code in text output (not `tool_calls`) | click, left_double, right_single, drag, hotkey, type, scroll, wait, finished, call_user-ish | GUI-model adapter parses text → canonical actions. Bounding-box tokens like `<\|box_start\|>` are model-specific. |
| SkyDive `computer.commands` | private WebRTC protocol (`/realtime/sd`-like) | unseen; overlay/annotation behavior confirmed in product | We match the *behavior* (annotate/pointer/clear), not the wire format. |
| microsoft/Hybrid-Computer-Use (Go, MIT) | MCP tool calls | dual-channel: AX-preferring ops (resolve element → invoke/set-value) + pixel ops (click/type/scroll at coords), batched execution, diff screenshot returns | Reference impl for pre-action coordinate validation + AX/GUI fallback ordering. |

## Canonical action set (from context/research/providers.md)

Actuation: `screenshot, left_click, right_click, double_click, middle_click,
move, drag, type, key (modifiers+combo), scroll, wait, cursor_position`
Overlay: `annotate {pointer|circle|draw|text, target, ttl}`,
`clear_annotations`, `pointer_emphasis`
Control: `ask_user`, `request_permission`, `done {summary}`
Metadata: every action carries `consequential: bool` → safety gate.

## Design constraints for the schema

- **Serde-first, JSON-Schema-able** — the same enum must serialize to OpenAI
  `tools[]` JSON-schema, MCP tool definitions (rmcp), and GUI-model parse
  targets. Prefer tagged-enum (`#[serde(tag = "action")]`) over free-form maps.
- **Dual-channel by construction** — every pointer action accepts either
  coordinates or an AX element handle/selector (`xa11y` locator); executor
  prefers AX-resolved targets, validates coordinates against element bounds
  (HCU pattern), falls back to pixels.
- **Versionable** — providers evolve action spaces independently; the schema
  needs a version field and forward-compatible deserialization.
- **Annotate is an action, not a side channel** — models emit it in the same
  stream; the executor routes overlay ops to the overlay subsystem so
  providers never need a second protocol.
- **Batchable** — providers emit `actions[]` arrays (OpenAI batches natively);
  the executor treats arrays as the unit of speculative execution with
  checkpoint boundaries around `consequential` items.

## Open questions for specify/plan

- Coordinate space: physical px vs logical vs normalized [0,1] — pick one
  canonical space (physical px + display id) and make adapters convert.
- AX handle lifetime: element refs are ephemeral; schema needs a
  "selector that survives" (role+name+bounds path) not a raw pointer.
- Does `screenshot` return pixels or diff-regions (HCU returns diffs to save
  tokens)? Likely executor-internal, not model-visible.
