# ADR — Value role-gate membership

## Status
Accepted — WI-0022 brainstorm.

## Decision
`value_likely` returns true for AT-SPI role names (lowercased):
slider, progress-bar, spin-button, scroll-bar, level-bar, entry,
password-text, combo-box, rating.

## Consequences
- Membership is the extension point — adding a role is a one-line
  change, no contract impact.
- entry/password-text included though many toolkits expose editable
  text via the Text iface instead; the interface check makes the
  probe free when Value is absent.
- Full editable-text extraction stays out of `value`'s contract —
  separate surface.
