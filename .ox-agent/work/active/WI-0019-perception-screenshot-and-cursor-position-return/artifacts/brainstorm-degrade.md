# Brainstorm — degrade semantics for missing data

## Option A — ok:false + error text (recommended)

`pointer_pos() -> None` → `Outcome.ok=false,
error="pointer position unavailable"`. `screenshot` with no capture
leg → `ok=false, error="capture unavailable"`. The model sees an
honest failure and adapts (matches the WI-0018 honest-degradation
contract in the errors channel).

## Option B — warnings channel

Ride `Observation.warnings` — WRONG channel: a perception pull is a
requested datum, not a channel degrade; ok:false is the truthful
result.

## Wait action

`Wait{ms}` stays `ok:true` with `summary="waited {ms}ms"` — the
executor already sleeps it (or should; verify executor handling).
