# Brainstorm — input-leg ladder shape

## Options
- **A. Pure ladder `Vec<Leg>` per (compositor, bus)** — Wlroots→[Wlr,Portal-if-bus], Gnome/Kde→[Portal-if-bus], Other→[Wlr,Portal-if-bus], NotWayland→[]. Executed in order, first success wins. Pure fn is hermetically testable; execution stays in pick_input.
- B. Try-everything: attempt wlr then portal on every Wayland session — same coverage, but spams enigo-init warnings on GNOME/KDE where wlr protocols never exist. Rejected: noise per session, ADR maps families deliberately.
- C. Async portal-presence probe at detect — needs runtime in sync detect(); rejected (discovery).

## Recommendation
A — matches ADR family mapping, adds only missing edges.
