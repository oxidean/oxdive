# Decision: single LinuxComputer with per-leg trait objects

Status: accepted 2026-12-15 (WI-0002 brainstorming).

## Decision

One `LinuxComputer` implements `Computer`. Construction probes the
session (`XDG_SESSION_TYPE`, `WAYLAND_DISPLAY`, compositor) and builds
four independent legs — capture, input, hotkey, ax — each a boxed
per-leg trait object; absent legs are `None`. `capabilities()` composes
from constructed legs.

## Rationale

- Wayland is not one backend (wlroots vs GNOME/KDE differ per
  capability) — per-leg dispatch is the only honest shape; a
  session-level type would re-implement the same dispatch internally.
- Mixed sessions are real (XWayland under Wayland): per-leg fallback
  handles capability splits naturally.
- os-strategy ADR already prescribes runtime detection; this is its
  structural form.

## Rejected alternatives

- Per-backend `X11Computer`/`WaylandComputer` chosen once — duplicates
  dispatch, forces a hidden "partial wayland" composite.
- Compile-time cfg split — kills the single-binary goal.

## Risks accepted

- Four leg-traits is more surface than a monolith; keep each leg trait
  small (capture / input / hotkey / ax) so the seam survives if a leg
  later splits (e.g. wl-cast fallback).
