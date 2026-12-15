# Cluster: session architecture

## Option A — `gui_model` as a mode inside compat
One provider, `mode: gui-model` extra swaps the tool surface for the
doubao template + dsl parse. Pros: zero transport duplication, all
existing session machinery (history trim, corrective retry, SSE).
Cons: compat already carries 3 modes (batched/per-action/jsonprompt) —
a 4th dialect deepens the match arms; gui-model's turn cycle differs
(no tool_call ids, one action per turn, frame every turn) so the
shared code shrinks to wire+sse+http anyway.

## Option B — `provider/gui_model` sibling module reusing wire/sse
New module; imports `compat::{wire,sse}` pieces, own session loop +
history (text-form Thought/Action entries, not ChatMessage tool
calls). Pros: clean dialect boundary, spec-clean failure modes,
removable. Cons: duplicates ~150 lines of http/sse glue.

## Option C — generic text-action dialect trait on a shared session
`trait ActionDialect { system(), parse(text)->Vec<Action> }` with
compat-tools and gui-dsl impls over ONE session. Pros: elegant for
future dialects (ACP text?). Cons: over-abstracts for two users; the
compat session's tool-call invariants leak into the trait shape.

## Lean: B — dialects differ enough that the shared part is just
transport; a sibling keeps compat's match arms untouched.
