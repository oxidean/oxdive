# Decision: portal-first Wayland legs, wl-cast deferred

Status: accepted 2026-12-15 (WI-0002 brainstorming; refines the wlroots
note in `os-strategy.md` — wl-cast stays declared but unimplemented
this WI).

## Decision

- **Capture:** xcap's built-in portal path (ashpd ScreenCast/Screenshot
  + PipeWire) — covers GNOME/KDE/wlroots-with-portal with no new code.
- **Input:** enigo `wayland` feature on wlroots; own ashpd 0.13
  `remote_desktop` client for GNOME/KDE — best-effort, cap-flagged.
- **Hotkey:** own ashpd `global_shortcuts` client — portal presence
  varies (KDE/GNOME), cap-flagged.
- **`wl-cast` deferred:** it only reaches wlroots, which enigo-wayland
  + portal already cover. Kept in Cargo.toml as the documented fallback
  if portal remote-desktop proves too flaky in manual validation.

## Rationale

- Portal is the distribution-agnostic, flatpak-friendly path — aligns
  with WI-15 packaging.
- Avoids maintaining two capture + two input stacks on wlroots for a
  niche coverage slice; wl-cast 0.2 is young.

## Rejected alternatives

- wl-cast in now for wlroots — extra stacks for marginal coverage.
- X11-only this WI — violates the WI's stated Wayland best-effort scope.

## Risks accepted

- Portal remote-desktop input on GNOME/KDE is uneven; if validation
  fails, wl-cast promotion is the recorded fallback (one leg swap under
  the per-leg seam).
