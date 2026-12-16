# WI-0019 discovery — perception: screenshot/cursor_position return real data

## Finding

Model-pull perception actions are `ok:true` no-ops:

- `Action::Screenshot | Action::CursorPosition | Action::Wait` → `{}` at
  `crates/oxdive/src/computer/enigo_input.rs:196` (x11/linux + shared
  enigo path); `portal.rs:376` same for the Wayland leg.
- The observation channel (`TurnResult`, provider.rs:42) has
  `call_id/ok/error/summary` — NO data payload. `Outcome`
  (computer.rs:115) has `index/ok/error/diff` — no data payload either.
- Live evidence (WI-0017 live run): the model called `screenshot`,
  received `ok`, saw nothing — inferred screen state from AX alone.

## Data path that must exist

`screenshot`: input-side no-op today, but the frame already exists —
the `Capture` leg (`trait Capture`, computer/mod.rs:109) produces
`Frame { display_id, width, height, format, data: Bytes }` (PNG or
RGBA). The executor's `act()` must route perception actions to the
capture/input legs and return the bytes.

`cursor_position`: `trait Input::pointer_pos() -> Option<(i32,i32)>`
(computer/mod.rs:124) already exists and is implemented on X11 —
the answer is produced; it is just discarded.

## Contract seams to extend (decision space)

1. `Outcome` gains a data payload — e.g. `data: Option<OutcomeData>`
   with `Frame { .. }` / `Point { x, y }` variants; executor fills it
   for perception actions; `TurnResult` mirrors it for provider
   delivery.
2. Compat serialization: frame → `Part::image(data_url)` tool-result
   content (matches the obs path's `frame_data_url`); point → text
   part. JsonPrompt gets text `{"x":..,"y":..}` / a frame note.
3. Honest degrade per WI-0018: `pointer_pos()` `None` → `ok:false`
   with "position unavailable"; `screenshot` on a capture-less backend
   → `ok:false` (or reuse the warnings channel).
4. `Action::Wait` stays a no-op result (`ok:true`, elapsed summary).

## In scope / non-goal

In scope: real screenshot + cursor data through both compat modes on
all three substrates; degrade when legs absent. Non-goal: new actions,
video/streaming, per-display screenshot selection.
