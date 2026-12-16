# Brainstorm — role-gate membership

## Problem
Which AT-SPI role names get the Value interface check?

## Evidence
AT-SPI role → Value mapping in the wild (GTK/ATK bridge, Qt bridge):
- `slider`, `progress-bar`, `spin-button`, `scroll-bar`, `level-bar`
  — canonical Value implementers.
- `entry`/`password-text` — some toolkits map editable current text
  through Value; many use Text iface instead. Include: interface
  check makes it free when absent.
- `combo-box` — GTK exposes Value on some combos (current selection).
- Anything else is rare enough that missing it is the accepted cost.

## Decision
Gate set (AT-SPI role-name strings, lowercased):
`slider`, `progress-bar`, `spin-button`, `scroll-bar`, `level-bar`,
`entry`, `password-text`, `combo-box`, `rating` (GTK rating widget —
Value maps cleanly).

`value_likely(role: &str) -> bool` — pure, one match on the
lowercased role the walker already resolved.

## Explicit non-goals
- UIA RangeValue / AXValue parity — separate legs, separate WIs if
  needed (Linux-only scope per item title).
- Text iface (full editable content) — `value` is the scalar/short
  field; full text extraction is a different contract surface.
