# Decision: AT-SPI2 tree walk for AxSelector resolution

Status: accepted 2026-12-15 (WI-0002 brainstorming).

## Decision

`Target::Ax` resolves via an atspi tree walk matching `role`/`name`/
`path`/`bounds_hint`; the matched node's `GetExtents` (screen-absolute
coords) feeds pointer dispatch at center. Degradation ladder: selector
match → `bounds_hint` → typed resolve error. Absent a11y bus →
`ComputerCaps.ax = false` and `Target::Ax` errors cleanly.

## Rationale

- The action-protocol ADR makes Ax the first-tried target — refusing to
  resolve it would teach providers to never send Ax on Linux; the AX
  channel is not optional.
- GetExtents returns screen coordinates → direct enigo dispatch, no
  coordinate translation.
- Toolkit unevenness (GTK strong, Qt variable, raw-X11 none) is handled
  by the documented ladder, matching substrate.md's axx lessons
  (timeouts + blacklist for hanging apps).

## Rejected alternatives

- Pixel-only (Ax always errors) — violates schema intent.
- OCR/vision AX emulation — WI-0013 (GUI-model) territory, not
  substrate.

## Risks accepted

- AT-SPI walks can hang on misbehaving apps → per-call timeouts +
  app blacklist state, cribbed from `nimbusxr/axx`.
