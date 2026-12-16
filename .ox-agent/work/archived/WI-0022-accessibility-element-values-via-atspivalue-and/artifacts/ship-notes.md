# WI-0022 ship notes — element values via AtspiValue

## Release note
`AxNode.value` is populated on the Linux AT-SPI leg: sliders, spin
buttons, progress/scroll/level bars, entries and combo boxes now
carry `Value.text()` or `"cur [min-max]"` into the model's tree view.

## Rollout evidence
- Role-gated probe (9 roles, hyphen/space-normalized) →
  `Proxies::value()` interface check → 4 IPC-bounded reads, each
  degrading independently; never fails `walk`.
- 8 hermetic atspi tests (gate, encoding, float trimming, non-finite
  guards); workspace 237 green; clippy/deny/fmt clean.
- Live WSLg session reached `Done` (degrade path exercised).

## Rollback
Revert `af8ff8b` (+ review fix commit). `value` returns to `None`;
no consumers depend on it yet — zero-risk.
