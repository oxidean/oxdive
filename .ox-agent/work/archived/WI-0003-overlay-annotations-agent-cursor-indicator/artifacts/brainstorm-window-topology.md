# Brainstorm — overlay window topology

## Question
One overlay window per `Monitor` vs a single window spanning the union of all displays.

## Options

### A. Per-display windows (recommended)
- Each `xcap::Monitor` gets its own LayerShell/PopUp window at its bounds +
  scale factor. Global px → window-local translation per display.
- Pros: correct under mixed DPI/scaling (each window gets its own
  `scale_factor`); matches how compositors clip layer surfaces to outputs;
  display add/remove = open/close one window.
- Cons: N entities to keep in sync; a `Draw` stroke crossing displays must be
  clipped per window (rare — targets are within one display by construction).

### B. Single union window
- One window sized to the union of all monitors; one scene.
- Pros: single entity, trivial coordination.
- Cons: wrong on mixed-DPI (one scale factor for all); union of discontiguous
  layouts covers dead space; compositors may clip or misplace a window that
  exceeds an output's bounds — fragile on Wayland (surfaces are per-output
  already) and pointless on X11 multi-head.

### C. Primary-display only
- Overlay only on the primary monitor; annotate ops on other displays degrade
  to emphasize/none.
- Pros: smallest surface.
- Cons: feature hole — sessions on secondary displays lose annotations;
  SkyDive parity argument is per-screen, not primary-only.

## Recommendation
A — per-display windows. Cost is a per-display entity map; correctness under
mixed DPI is the point of the overlay.
