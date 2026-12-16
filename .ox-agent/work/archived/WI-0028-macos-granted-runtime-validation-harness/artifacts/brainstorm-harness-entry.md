# Option cluster — harness entry surface

## Option A: `packaging/macos/granted-check.sh` (bash)
Mirrors the packaging script convention; runs doctor (binary or
cargo run), then `OXDIVE_TEST_DISPLAY=1 cargo test e2e_ -- --ignored
--test-threads 1`, prints a PASS/FAIL report. Needs rustup+cargo.
+ existing conventions; reviewable in CI smoke (bash -n/shellcheck)
- requires a full source checkout + toolchain
## Option B: `oxdive doctor --live` submode
A `--live` flag on doctor that runs a real capture+move+ax assertion
inside the binary — runnable from the .app without cargo.
+ runnable anywhere the binary runs; no toolchain
+ real "harness" UX — the thing a user actually invokes
- new code path in the bin; the e2e suite still needs cargo anyway,
  so it duplicates (not replaces) the test coverage
## Recommendation: A as the primary seam + a thin `--live`-style smoke
is explicitly DEFERRED (documented); the script is the smallest real
coverage.
