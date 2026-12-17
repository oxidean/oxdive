# Spec — WI-0019: perception actions return real data

Intent: `screenshot` and `cursor_position` stop being `ok:true` no-ops
— they return the actual datum (frame bytes / pointer coords) through
the results channel to the model, with honest `ok:false` degrade when
the producing leg is absent. Governing ADRs:
`perception-data-payload`, `perception-frame-delivery`,
`perception-degrade-semantics` (+ `observation-warnings` for channel
semantics).

## Contracts

1. **`OutcomeData`** (oxkite-core, `computer.rs`):

```rust
pub enum OutcomeData { Frame(Frame), Point { x: i32, y: i32 }, Text(String) }
```

   `Outcome` gains `data: Option<OutcomeData>`; `TurnResult`
   (provider.rs) gains `data: Option<OutcomeData>`. `OutcomeData` and
   `Frame` gain the full derive set used by sibling core types
   (`Serialize, Deserialize, JsonSchema` where applicable) so the
   payload serializes through `TurnResult`.

2. **Substrate `act()` interception** (all three impls): in the
   per-action match, `Screenshot` and `CursorPosition` are substrate
   actions (like `Wait`), never reaching `input.act()`:

   - `CursorPosition` → `input.pointer_pos()` →
     `Outcome{ ok:true, data:Some(Point{x,y}) }`; `pointer_pos()->None`
     or no input leg → `ok:false, error:"pointer position
     unavailable"`. enigo_input's no-op arm is removed for this action.
   - `Screenshot` → `capture.frame(displays.first().id)` →
     `Outcome{ ok:true, data:Some(Frame(..)) }`; capture leg absent or
     frame `Err` → `ok:false, error:"capture unavailable"/"{e}"`.
   - `Wait{ms}` unchanged (`ok:true`, elapsed summary — summary text
     gains `waited {ms}ms`).

3. **Session plumbing** (`session.rs`): the `TurnResult` built from
   each `Outcome` copies `outcome.data` — the pending-results channel
   carries it to the provider unchanged (results-channel ADR).

4. **Compat serialization** (`provider/compat/mod.rs` tool-result
   builder): `OutcomeData::Frame` → `Part::image(frame_data_url(f))`
   in BatchedTools; in JsonPrompt mode → text part `screenshot
   captured (PNG {w}x{h})`. `Point` → text `{"x":x,"y":y}` both modes.
   `Text` → text passthrough.

5. **Degrade**: per `perception-degrade-semantics` — a missing datum
   is `ok:false` + error text (errors channel), never a warnings entry
   and never `ok:true` empty.

## Non-goals

New actions; video/streaming; per-display screenshot selection;
ACP/guimodel data serialization beyond what their existing results
paths already pass (TurnResult.data flows through; no new parts).

## Acceptance criteria

- AC1: FakeComputer/stub legs — `cursor_position` batch → Outcome
  carries `Point{x,y}`; `pointer_pos()->None` → `ok:false` +
  "unavailable" error (linux-level, stub legs per WI-0018 seam).
- AC2: `screenshot` batch → Outcome carries `Frame`; no capture leg →
  `ok:false` + "capture unavailable".
- AC3: session→TurnResult plumbing — queued Outcome data reaches the
  journaled `Prompt.results[i].data` (testkit ScriptedSession).
- AC4: compat — tool-result for a Frame datum contains an image part
  (BatchedTools); JsonPrompt mode contains the text note.
- AC5: `wait` regression — stays `ok:true`, summary says "waited".
- AC6: live WSLg/Ninfer — model pulls `screenshot`/`cursor_position`,
  receives a truthful result (frame → image part is N/A on WSLg —
  capture fails → `ok:false` "capture unavailable"; cursor_position
  returns real coords), session still completes.
