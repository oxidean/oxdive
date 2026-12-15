# Decision: env-gated display tests for substrate work

Status: accepted 2026-12-15 (WI-0002 specification; convention applies
to WI-0011/14 substrate WIs too).

## Decision

`cargo test` stays hermetic — every test needing a real display/session
is `#[ignore]`-gated behind `OXDIVE_TEST_DISPLAY=1`. CI proves them in a
dedicated step under `dbus-run-session xvfb-run` (plus
`at-spi-bus-launcher` for the AX leg). Bare-metal compositor validation
(GNOME/KDE/Sway) is a release gate, not a per-commit gate — matches
os-strategy ADR.

## Rationale

- Contributors/CI must be able to run the suite with no display; default
  green is a contribution gate.
- xvfb+dbus gives a real X11 display + a11y bus — integration coverage
  without human-attached hardware.
- Manual paths (portal consent UX, real compositors) cannot be
  automated meaningfully; naming the release gate keeps them honest
  instead of pretending CI covers them.

## Rejected alternatives

- Feature-flag tests (`--features display-tests`) — heavier than env +
  ignore, and conflates build config with runtime environment.
- Mock-only testing — FakeComputer covers executor logic; it does not
  validate that xcap/enigo/atspi actually work.

## Risks accepted

- Ignored tests can silently rot → the CI display step is mandatory, not
  optional; a red display step blocks merge like any other leg.
