# Decision: missing perception data returns `ok:false`, not a warning

Status: accepted 2026-12-16 (WI-0019 brainstorming).

## Decision

`pointer_pos() -> None` → `Outcome.ok=false`,
`error="pointer position unavailable"`. `Screenshot` with no capture
leg → `ok=false`, `error="capture unavailable"`. `Wait` stays
`ok:true` with an elapsed summary.

## Why

- A perception pull requests a datum; when it can't be produced the
  result is `ok:false` — the errors channel, not the warnings channel
  (WI-0018's warnings carry channel degrades on pushed observations;
  this is a requested datum).
- The model can adapt on a clean failure (skip visual reasoning, use
  AX); an `ok:true` empty result taught it the pull worked — the
  exact silent-degrade class WI-0017/0018 just fixed.

## Rejected

- Warnings channel: wrong channel semantics for a requested datum.
