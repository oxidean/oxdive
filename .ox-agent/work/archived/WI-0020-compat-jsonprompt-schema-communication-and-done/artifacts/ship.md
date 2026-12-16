# WI-0020 ship readiness — JsonPrompt schema communication + done ergonomics

## What ships

`ACTION_VARIANTS` enumeration inlined into the JsonPrompt system
addendum; `#[serde(default)]` on `Done.summary` at both parse seams;
per-item action parsing that names rejected variants. Commit `cafee7a`.

## Release notes

- JsonPrompt-mode models are told the real action set up front —
  no more hallucinated `mouse_move`/`dx_dy` against an unsent schema.
- A bare `{"action":"done"}` works — no corrective turn.
- Unknown variants now error naming the rejected token instead of
  silently landing `Action::Unknown` (the corrective message tells
  the model exactly what it rejected).

## Rollout evidence

- 230 tests green incl. 5 new
- AC6 live pinned-jsonprompt on WSLg+Ninfer: only valid variants,
  Done in one turn
- fmt / clippy --all-targets / deny / doc / workspace-check green

## Rollback

`git revert cafee7a` — restores prior addendum + strict parse.

## Outstanding gates

Ship approval (this request). None other.
