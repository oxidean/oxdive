# Brainstorm — events-leg bus guard

## Options
- **A. Gate `PortalInputEvents::new()` on `probe.has_session_bus` in
  mod.rs** — mirrors pick_input's guard one-for-one; cap honest.
- B. Move the guard inside `new()` (return Err without bus) — needs the
  probe passed in; same effect, more plumbing. Rejected.
- C. Probe GlobalShortcuts interface presence lazily in listen() —
  cap stays optimistic; doesn't fix the lie. Rejected as the fix
  (noted as future hardening).

## Recommendation
A.
