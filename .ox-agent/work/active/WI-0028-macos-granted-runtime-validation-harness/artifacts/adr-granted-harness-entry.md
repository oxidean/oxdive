# ADR: granted-runtime harness entry — bash script, binary mode deferred

## Decision
The harness entry is `packaging/macos/granted-check.sh`: doctor
preflight (grant gate, exit 1 on missing critical) → e2e suite
(`OXDIVE_TEST_DISPLAY=1 cargo test e2e_ -- --ignored
--test-threads 1`) → PASS/FAIL report. A binary `--live` smoke mode is
explicitly deferred.

## Rationale
A script needs zero new production code beyond the pointer_pos arm;
it follows the packaging/* convention (shellcheck-reviewed in CI
smoke). A binary mode would let the .app self-validate without cargo,
but it duplicates the e2e coverage and enlarges the shipped surface
before a real consumer exists.

## Consequences
- Harness requires rustup + source checkout (dev-machine path).
- If a .app-only validation need appears later, --live is the
  documented upgrade.
