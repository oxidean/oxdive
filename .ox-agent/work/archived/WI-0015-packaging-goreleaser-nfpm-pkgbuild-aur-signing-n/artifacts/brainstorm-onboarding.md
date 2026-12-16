# Brainstorm — permission onboarding UX scope

The WI title's second half. Two separable surfaces.

## Surface 1 — `oxdive doctor` CLI (RECOMMENDED, all OSes)

Subcommand probing every grant/cap and printing a checklist + remediation:
- macOS: reuses `GrantStatus`/`accessibility_trusted`/CGEventTap probe/SCK probe
  → rows for Screen Recording, Accessibility, Input Monitoring, Microphone; each
  missing grant prints its `x-apple.systempreferences:` deep-link; `--open` flag
  launches the panes.
- Windows: caps + note that elevated-window input needs signed `uiAccess` build.
- Linux: caps + compositor note (X11 full; Wayland = portal consent on first use).
- Exit code 0 when ready, 1 with a missing-critical-grant count — scriptable.
- Signing identity line (ad-hoc/Developer ID/Authenticode digest).

## Surface 2 — in-bar macOS walkthrough (optional scope)

First-run checklist card in the GPUI bar on macOS: per-grant row, status dot,
"Open Settings" button (deep-link), live re-probe on window focus. Blocks session
start on the two hard gates (Screen Recording + Accessibility); Input Monitoring
+ Mic are soft-warned.

- Pros: real SkyDive-parity UX; grants are THE macOS failure mode.
- Cons: new UI surface — the bar's first onboarding card; ~a day of GPUI work;
  poll-on-focus is a new event wire.
- Alternative minimal cut: bar shows "Run `oxdive doctor`" hint when macOS grants
  are incomplete (one status line, no card UI).

## Recommendation

Surface 1 in scope for WI-0015 (cheap, all-OS, scriptable). Surface 2 = the
status-line hint only; the full walkthrough card becomes a backlog item — it's a
UI feature that deserves its own WI, not a packaging footnote.
