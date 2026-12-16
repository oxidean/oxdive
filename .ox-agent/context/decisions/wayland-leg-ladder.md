# Decision: wlr↔portal fallback ladder + bus-gated portal legs

Status: accepted 2026-12-16 (WI-0025; refines `wayland-legs`).

## Decision

- `pick_input` runs a pure per-(compositor, has_session_bus) ladder:
  Wlroots → [Wlr, Portal-if-bus]; Other → [Wlr, Portal-if-bus];
  Gnome/Kde → [Portal-if-bus]; NotWayland → []. First successful
  construction wins.
- `PortalInputEvents` selection gates on `has_session_bus` — same
  necessary-condition rule as portal input. Without a bus the leg is
  absent and `global_hotkey` reports false.
- `pointer_pos` stays None on portal (no RemoteDesktop query exists) —
  documented platform limit, not a defect.

## Rationale

- `Other` covers wlroots-family compositors the name list misses
  (niri, river, wayfire); wlr-first is strictly more coverage.
- Wlroots-with-bus gains a fallback when enigo init fails on a
  name-matched but protocol-less session.
- Bus gate makes the cap flag honest at the cheapest necessary
  condition; interface presence stays async-impossible at detect.

## Rejected alternatives

- Try wlr on GNOME/KDE too — enigo init warns every session for a
  protocol that never exists.
- Async GlobalShortcuts presence probe — `detect()` is sync.

## Risks accepted

- A bus without a GlobalShortcuts implementation still reports
  `global_hotkey: true` (mechanism-exists semantics, per ADR).
