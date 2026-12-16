# Brainstorm — overlay availability vs headless degrade

## Question
When there's no display / GPUI can't open windows (headless CI, `run` on a
server), what happens to annotate ops?

## Options

### A. NullOverlay + logged downgrade (recommended)
- `run` probes display availability at startup; no usable display → keep
  `NullOverlay`, log once ("overlay unavailable — annotations dropped"),
  annotate ops still `Ok` (they're fire-and-forget by contract). `caps`/
  events may note `overlay: false` so providers aren't misled.
- Pros: matches the trait's semantics (ops never block the task); headless
  sessions still work end-to-end; providers can key on the flag.

### B. Hard fail
- Refuse to start without a display.
- Cons: pointless — substrate + loop are fully functional headless; an
  annotation surface is progressive enhancement, not a gate.

### C. Queue-and-wait
- Buffer ops until a display appears.
- Cons: complexity for a vanishingly rare transition; annotations are
  ephemeral anyway.

## Recommendation
A — degrade silently-ish (one log line, one event flag), never gate the task.

## Note — a 5th cluster (coordinate translation) is NOT a decision:
the math is forced (global logical px → per-window local via Monitor bounds
+ scale_factor, shared helper with input legs). Recorded here so brainstorm
scope stays honest.
