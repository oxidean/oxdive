# Decision: gui-model DSL parsing + coordinate space + terminal ops

Status: accepted 2026-12-15 (WI-0013 brainstorming).
Analysis: `work/active/WI-0013-*/artifacts/brainstorm-dsl-parse.md`,
`brainstorm-terminal-calluser.md`.

## Decision

A strict hand parser (`dsl.rs`) maps the UI-TARS doubao DSL to
`Action` — unknown ops and malformed coords hard-reject into the
corrective path; nothing is guessed.

- Frames are pre-resized to a fixed width (`gui_model.image_max_w`,
  default 1000px) before upload — model space then equals sent-image
  space, so display coords = point × display_w / image_w. This is
  deterministic and matches the models' training distribution.
- Box forms `[x1,y1,x2,y2]` resolve to center; `<point>x y</point>`
  and `(x,y)` normalize to the same point.
- Multi-action lines collect into one `ActionBatch` preserving order.
- Terminal ops: `finished(content)` → `Event::Done{summary}`;
  `call_user()` → `Event::Chunk` marker + `Status(Paused)` (parks for
  steer, SkyDive "agent asks user" parity); `wait()` → `Wait(5000)`;
  mobile ops (press_home/back, long_press, open_app) → reject.
- `type(content)`: literal `\n` inside content maps to Enter presses
  inside the typed string (doubao contract uses `\n` to submit).
