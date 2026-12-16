# Decision: overlay window topology — per-display surfaces

Status: accepted 2026-12-15 (WI-0003 brainstorm).

## Decision

The annotation overlay opens **one window per `Monitor`**: each xcap display
gets its own `WindowKind::LayerShell` (Wayland) or `WindowKind::PopUp`
(X11) window at that display's bounds and scale factor. A shared
`OverlayScene` model projects into each window; global px → window-local
translation happens per display.

## Rationale

- Mixed-DPI correctness: each GPUI window reports its own `scale_factor()`;
  a single union window picks one factor and misrenders on the rest.
- Compositor reality: Wayland layer surfaces are already per-output; a union
  window gets clipped or anchored wrong on discontiguous layouts.
- Display hotplug maps to open/close one window, not relayout.

## Rejected

- Single union window — one scale factor for all displays; fragile on
  discontiguous monitor layouts; pointless on Wayland.
- Primary-display only — sessions acting on secondary displays would lose
  all annotations; the parity argument is per-screen.

## Risks

- A `Draw` stroke crossing displays must be clipped per window — targets
  are within one display by construction, so this is a rare guard, not a
  hot path. N entities stay in sync through the shared scene model.
