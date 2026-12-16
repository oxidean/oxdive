# Brainstorm: canonical action schema

Inputs: `context/research/action-spaces.md` (provider surfaces + design
constraints). The schema is the project's `computer.commands` equivalent —
the one thing every adapter, executor, test, and the MCP server speaks.

## Q1: Representation

**A1: tagged serde enum (recommended)**
`#[serde(tag = "action", rename_all = "snake_case")]` over per-variant
payloads; `schemars` derives the JSON-Schema that OpenAI `tools[]`, MCP
tool defs, and docs all consume from one source.
+ Exhaustive match in the executor — adding a variant is a compile error
  everywhere it matters; forward-compatible via `#[serde(other)]` catch-all
  → `Action::Unknown`.
− Tagged-enum JSON-schema is a `oneOf` — some weaker tool-call models emit
  malformed variants more often than flat args; mitigate with tolerant
  deserialization + a `raw` passthrough on `Unknown`.

**A2: OpenAI-native flat struct** `{action, coordinate?, text?, keys?, ...}`
+ Wire-identical to the `computer` tool — zero mapping for the flagship
  provider.
− Everything optional = validation by convention; every other provider
  maps onto lossy optional soup; the wrong trade to privilege one adapter.

**A3: trait-object commands** (`dyn Command`) — doesn't serialize; out.

**Recommendation: A1.**

## Q2: Coordinate space

**B1: physical px + `display_id` (recommended)** — matches every backend's
native unit (XTest/SendInput/CGEvent all take physical px); multi-monitor
needs the display disambiguator anyway.
**B2: normalized [0,1] float** — model-friendly (UI-TARS boxes are
normalized-ish) but loses precision to rounding and needs display context
anyway; keep as an *adapter input format*, not the canonical.
**B3: logical/DIP** — HiDPI maps differ per app toolkit; rejected.

Recommendation: **B1**, canonical + per-provider adapters convert.

## Q3: Pointer target identity

**C1: dual — `target: {point | ax_selector}` (recommended)** — every pointer
action accepts pixel coords OR a re-resolvable AX selector
`{role, name?, path?, bounds_hint}`. Executor prefers selector resolution
(xa11y locator), validates coords against resolved bounds (HCU pattern),
falls back to pixels.
**C2: raw AX handles** — handles are ephemeral per AT-SPI/UIA object
lifetimes; can't survive serialization; rejected.
**C3: pixels only** — throws away the AX-augmentation differentiator
(fewer misclicks vs SkyDive); rejected.

## Q4: Schema versioning & extension

- `schema_version: u32` on the envelope (actions arrive as `ActionBatch
  {schema_version, actions: Vec<Action>}`) — matches OpenAI's batched
  `actions[]` and is the speculative-execution unit.
- `consequential: bool` per action (gate flag, WI-5 consumes).
- Overlay ops in-schema: `Annotate{pointer|circle|draw|text, target, ttl}`,
  `ClearAnnotations`, `PointerEmphasis` — routed to overlay, never pixels.
- Control ops: `AskUser{question}`, `RequestPermission{reason}`,
  `Done{summary}`, plus `Screenshot` (model-pull perception) and `Wait`.

## Open questions for specify

- Does `ActionBatch` also carry `session_context` (which display, active
  app) or is that observe-side? Lean: observe-side.
- `key` combo grammar: `"ctrl+shift+t"` string vs `{modifiers:[], key:}`
  struct — struct recommended (models still emit strings; tolerant serde).
- Should `type` carry a `ime_safe` hint (substrate knows paste-path vs
  keystroke per backend)? Probably executor-internal.
