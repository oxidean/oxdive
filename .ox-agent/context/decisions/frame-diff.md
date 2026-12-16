# Decision: bbox-diff on X11 leg, None on portal leg

Status: accepted 2026-12-15 (WI-0002 brainstorming).

## Decision

X11 leg keeps the last frame and emits `FrameDiff` = bounding-box of
changed pixels (pixel-compare → rect + sub-image). Portal leg always
returns `diff: None` — legal per the contract's `Option<FrameDiff>`.

## Rationale

- Diffed frames are the latency lever against SkyDive's stream loop;
  proving the mechanism on X11 keeps the provider loop cheap from day
  one.
- Cheap to test under xvfb; honest `None` where no mechanism exists.

## Rejected alternatives

- Full frames everywhere — pushes a core latency feature to an unknown
  later WI; tax on every provider round-trip.
- XDamage / pipewire damage metadata — real work for marginal gain;
  recorded as a documented future optimization.

## Risks accepted

- Pixel-compare must handle stride/format correctly; bbox is coarser
  than damage regions (acceptable at agent time-scales).
