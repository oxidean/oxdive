# Brainstorm — observation diff strategy

**Question:** does `Outcome.diff`/`Observation.frame` get real diffing
now, or full frames only?

## Option A — bbox-diff on X11, None on portal (recommended)

X11 leg: keep last frame, compute bounding-box diff over changed pixels
(pixel-compare → `FrameDiff` rect + sub-image). Portal leg:
`diff: None` — legal per contract (`Option<FrameDiff>`).

- + Diffed frames are the latency lever against SkyDive's stream loop —
  worth having the mechanism in place on at least one leg.
- + Cheap to test under xvfb (synthetic screen changes).
- − Real logic to get right (stride, pixel format).

## Option B — full frames everywhere, diff=None always

- + Honest, minimal.
- − Every `act` returns full frames → token/bandwidth cost in the
  provider loop; pushes a core-latency feature to an unknown later WI.

## Option C — damage-region diffing (xcb damage ext / pipewire metadata)

- + Semantically correct diffs.
- − XDamage via xcb is real work; pipewire damage metadata varies by
  compositor — overkill for v1.

**Lean: A** — mechanism proven on X11, honest `None` elsewhere;
damage-ext upgrade is a documented future optimization.
