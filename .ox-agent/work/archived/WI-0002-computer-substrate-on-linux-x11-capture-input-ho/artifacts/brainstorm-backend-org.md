# Brainstorm — backend organization

**Question:** how is the Linux `Computer` structured across X11/Wayland?

## Option A — one `LinuxComputer`, runtime dispatch (recommended)

Single struct implementing `Computer`; ctor probes
`XDG_SESSION_TYPE`/`WAYLAND_DISPLAY`/compositor and builds whichever
legs are available. Each leg (capture/input/hotkey/ax) is a boxed trait
object behind the same `observe`/`act`/`capabilities` surface.

- + Matches os-strategy ADR's "session detect at runtime".
- + Mixed sessions real (XWayland apps under Wayland) — per-leg dispatch
  handles per-capability fallback naturally.
- + `ComputerCaps` composes from whichever legs constructed — honest
  degradation is structural, not bolted on.
- − Slightly more types (per-leg traits) than a monolith.

## Option B — per-backend `Computer` structs, chosen once

`X11Computer` / `WaylandComputer` selected at construction.

- + Simplest types.
- − Wayland is not one backend (wlroots vs GNOME/KDE differ per
  capability) → selection logic duplicates per-leg dispatch anyway;
  mixed-capability sessions force a "partial wayland" type that is
  secretly Option A.

## Option C — compile-time cfg split

`#[cfg]`-selected backends. Rejected: kills single-binary-distribution
goal; the whole point is one binary adapting at runtime.

**Lean: A.** Disagreement to preserve: B is viable if wlroots/portal
legs turn out cleanly separable — keep per-leg traits small so the seam
survives either way.
