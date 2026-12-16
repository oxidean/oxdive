# Decision: e2e tests ride the existing display-test leg with a serialized name filter

Status: accepted 2026-12-16 (WI-0030 brainstorming).

## Decision

- New e2e tests are `#[ignore]` + `OXDIVE_TEST_DISPLAY` gated under a
  `e2e_` name prefix in the `oxdive` crate — picked up by the existing
  `substrate display tests` step for free.
- The step gains a second, name-filtered, serialized invocation:
  `xvfb-run -a cargo test -p oxdive e2e_ -- --ignored --test-threads 1`
  — single-display xvfb cannot host parallel pointer tests.
- The wiremock provider-contract e2e needs no display — it runs as an
  ordinary (non-ignored) test in `cargo test --workspace`.

## Rationale

- Zero new CI time class; the xvfb/dbus/at-spi environment is already
  paid for.
- Name filtering gives a distinct signal without a second xvfb boot.

## Rejected alternatives

- Separate job — duplicates env setup for no isolation benefit.
- Parallel e2e — pointer tests on one virtual display race.
