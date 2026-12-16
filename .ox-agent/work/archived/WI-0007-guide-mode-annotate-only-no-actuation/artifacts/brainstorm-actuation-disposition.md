# Option analysis — disposition of model-emitted actuation in Guide mode

## A. Drop + failure result row

Each dropped actuation action produces `Outcome{ok:false, detail:"guide mode:
actuation disabled — describe the step instead"}` in the TurnResult.

- Pros: honest, simple; provider sees the denial and self-corrects via the
  canonical results channel (no special case — denials already ride results).
- Cons: user sees nothing at the target — model wanted to click "Save", user
  sees a transcript line, not a pointer at the Save button. Weaker than
  SkyDive's literal behavior.

## B. Auto-convert actuation → annotation at the target

`LeftClick(t)` becomes `Annotate{kind:Pointer, label:"click here", target:t}`
routed to the overlay instead of the input leg.

- Pros: SkyDive's literal Guide behavior — "point at the control, explain".
  The user's screen shows exactly where to act.
- Cons: silently rewrites model intent; a `Type`/`Key` has no meaningful point
  target half the time; batch semantics get murky (did the action "run"?).

## C. Hybrid — annotate the target AND report not-executed — RECOMMENDED

Actuation actions with a resolvable target are rewritten to
`PointerEmphasis`/`Annotate` at that target (executed via overlay, real
`Outcome`), AND the action's result row says not-executed: `"guide mode —
shown on screen, not performed"`. Actuation without a target (bare `Key`,
`Type` text) drops with the same not-executed result.

- Pros: screen feedback matches SkyDive; results channel stays truthful;
  no silent success; provider can still steer.
- Cons: conversion is a rewrite table — bounded (9 actuation variants).
