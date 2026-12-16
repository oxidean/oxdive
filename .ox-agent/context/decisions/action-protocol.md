# Decision: canonical action protocol

Status: accepted 2026-12-15 (WI-0001 brainstorming).
Prior art: `context/research/action-spaces.md`;
analysis: `work/active/WI-0001-*/artifacts/brainstorm-action-schema.md`.

## Decision

The canonical action schema is a **tagged serde enum**
(`#[serde(tag = "action", rename_all = "snake_case")]`) in `oxdive-core`,
with `schemars` deriving the JSON-Schema consumed by OpenAI `tools[]`,
MCP tool definitions, and docs — one source of truth.

- **Envelope:** `ActionBatch { schema_version: u32, actions: Vec<Action> }`.
  The batch is the provider-visible unit (mirrors OpenAI's batched
  `actions[]`) and the executor's speculative-execution unit.
- **Coordinates:** physical pixels + `display_id`. Normalized floats are
  an adapter input format only.
- **Targets:** every pointer action accepts `Target::Point { display_id,
  x, y }` or `Target::Ax(AxSelector { role, name?, path?, bounds_hint? })`.
  Executors prefer selector resolution, validate coordinates against
  bounds (HCU pattern), fall back to pixels. Raw AX handles are never
  serialized — they're ephemeral.
- **Action set:** actuation (`screenshot, left_click, right_click,
  double_click, middle_click, move, drag, type, key, scroll, wait,
  cursor_position`); overlay (`annotate {pointer|circle|draw|text, target,
  ttl}, clear_annotations, pointer_emphasis`); control (`ask_user,
  request_permission, done`).
- **Metadata:** every action carries `consequential: bool` (consumed by
  the WI-5 gate); `#[serde(other)]` catch-all deserializes unknown
  variants to `Action::Unknown` (unit variant — serde's catch-all cannot
  carry a payload; adapters needing the raw keep it pre-deserialization).
- **`key`** is a struct `{key, modifiers:[]}` with tolerant serde
  accepting `"ctrl+shift+t"` strings (models emit strings).

## Rationale

- Four provider transports serialize differently; the tagged enum is the
  only option that is simultaneously exhaustive (compiler forces handling)
  and JSON-schema-able for tool-call APIs.
- Dual targets preserve the AX-augmentation differentiator (fewer
  misclicks vs pixel-only SkyDive) while staying honest when AX is absent.
- Batched envelope matches how the strongest providers already emit
  actions and gives the executor natural checkpoint boundaries around
  `consequential` items.

## Rejected alternatives

- OpenAI-native flat optional struct — validation by convention; biases
  the whole protocol to one adapter.
- Normalized [0,1] coordinates — precision loss + still needs display
  context; adapters may accept it, canonical doesn't.
- Raw AX element handles — ephemeral, unserializable.

## Risks accepted

- `oneOf` JSON-schema is harder for weak tool-call models — mitigated by
  tolerant deserialization + `Unknown` passthrough, and by the capability
  probe falling back to coordinate-prompt mode.
- Schema version discipline is manual until a second provider ships —
  bump `schema_version` on any breaking variant change.
