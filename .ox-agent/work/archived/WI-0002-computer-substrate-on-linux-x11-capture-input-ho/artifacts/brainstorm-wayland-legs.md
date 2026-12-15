# Brainstorm — Wayland leg coverage

**Question:** which mechanisms fill capture/input/hotkey on Wayland, and
does `wl-cast` belong in this WI?

## Option A — portal-first, wl-cast deferred (recommended)

- Capture: xcap's built-in portal path (ashpd ScreenCast/Screenshot) —
  zero new code; works on GNOME/KDE/wlroots-with-portal.
- Input: enigo `wayland` feature for wlroots; our ashpd
  `remote_desktop` client for GNOME/KDE (best-effort).
- Hotkey: ashpd `global_shortcuts` client (ours; portal availability
  varies → caps flag).
- `wl-cast` deferred — it only covers wlroots, which enigo-wayland +
  portal already reach; adds a second capture path to maintain for
  marginal coverage.

- + Fewest moving parts; portal is the distribution-agnostic path
  (flatpak-friendly too, future-proofing WI-15).
- − Portal consent UX per session; remote-desktop portal input on
  KDE/GNOME is uneven in practice.

## Option B — wl-cast in for wlroots, portal for the rest

- + wlroots input without portal prompts (Sway users get seamless).
- − Two input stacks, two capture stacks on wlroots; `wl-cast` 0.2 is
  young — maintenance surface now for a niche slice.

## Option C — X11-only this WI, Wayland stub

- + Smallest WI.
- − Violates the WI title's "Wayland portal best-effort" scope; and
  wlroots users (a real slice of the Linux-first audience incl. Sway
  devs) get nothing.

**Lean: A**, with the caveat preserved: if portal remote-desktop proves
too flaky in manual validation, B is the fallback — wl-cast stays in
Cargo.toml (already declared) so the door is open.
