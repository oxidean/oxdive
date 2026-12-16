# WI-0025 discovery — wayland portal leg completeness

## Gap
`wayland-legs` ADR promises cap-flagged best-effort portal legs. Two
divergences in the wired matrix (linux/mod.rs:52-68, wayland_wlr.rs:14):

1. **Events leg ignores `has_session_bus`.** `pick_input` guards portal
   on the bus (wayland_wlr.rs:24-27); `PortalInputEvents::new()` is
   unconditional (mod.rs:64) and infallible — `events: Some` on bus-less
   Wayland → `global_hotkey` cap true, `listen()` task dies immediately
   on `global_shortcuts proxy` every session. Inconsistent + lying cap.
2. **No wlr↔portal fallback ladder.** `Wlroots` → wlr only (no portal
   fallback if enigo init fails); `Other` → portal only (never tries
   wlr, though unknown compositors like niri/river/wayfire carry wlr
   protocols). Both directions leave coverage on the table.

## Not gaps
- Capture: xcap 0.10 auto-routes to `wayland_capture` on
  `WAYLAND_DISPLAY` (xcap src/linux/capture.rs:16) — ashpd+pipewire
  compiled in; frame failures already degrade per WI-0018.
- `pointer_pos`: `Input::pointer_pos` defaults None; RemoteDesktop
  portal exposes no pointer query — hard portal limit (doc note).
- Portal interface *presence* beyond the bus: `detect()` is sync, a
  real probe needs async — bus-gate is the honest floor; the
  "presence = mechanism exists" doc semantics already cover the rest.

## Seams
- `wayland_wlr::pick_input(probe, log)` — pure decision is extractable:
  a `Vec<InputLeg>` ladder (Wlr | Portal) per (compositor, has_bus),
  executed in order. Hermetic-testable; `pick_input` keeps env-touching
  construction.
- `linux/mod.rs:59-68` — events arm gains the same bus guard.
