# Option cluster — CI wiring for the e2e suite

## A. Extend the existing `substrate display tests` step (RECOMMENDED)
New `#[ignore]`d e2e tests in `-p oxdive` are picked up by the current
`xvfb-run -a cargo test -p oxdive -- --ignored` invocation automatically.

- +: zero yaml; zero new CI time budget class; same dbus/at-spi env
- -: e2e failures share a step label with substrate-leg failures — slightly
  weaker signal attribution (mitigated by test names `e2e_*`)

## B. Separate named step `session e2e tests` in the linux job
Split the `--ignored` run into two invocations by name filter
(`xvfb-run -a cargo test -p oxdive e2e_ -- --ignored`).

- +: precise signal; can time-box the e2e separately
- -: second xvfb boot ~2-4s; duplicates the dbus dance
- Note: name-filter still needs `--ignored` — both run regardless; a filter
  means adding it does NOT reduce the other step's coverage

## C. Wiremock provider leg — where?
A CompatProvider-against-wiremock e2e (real HTTP loop, scripted tool_calls)
needs NO display at all — it runs under FakeComputer.

- Recommendation: put it in the normal `cargo test --workspace` run as an
  ordinary test (no `#[ignore]`), not the display step — it shouldn't pay or
  depend on xvfb.

Open question (resolved toward B): whether e2e hangs need `--test-threads 1`
— macOS leg already serializes; xvfb is single-display so parallel tests
could fight over the pointer → serialize the e2e filter run.
