# WI-0028 spec — macOS granted-runtime validation harness

## Contracts

### 1. `crates/oxdive/src/main.rs` — cfg widen
`mod e2e` gate widens from `all(test, any(linux, windows))` to
`all(test, any(linux, windows, target_os = "macos"))`.

### 2. `crates/oxdive/src/e2e.rs` — pointer_pos macOS arm
New `#[cfg(target_os = "macos")] fn pointer_pos() -> (i32, i32)`:
`CGEventSource::new(CGEventSourceStateID::CombinedSessionState)` →
`CGEvent::new(src)` → `.location()` → cast f64→i32 (trunc).
Direct core-graphics call — independent of the enigo write path
(pointer-pos-macos ADR). Header comment updated: macOS no longer
"excluded" — degrade asserts remain its CI coverage, granted
machines run the full suite.

### 3. `packaging/macos/granted-check.sh` — harness entry
`bash packaging/macos/granted-check.sh [--bin <path-to-oxdive-or-app>]`
- Step 1 preflight: run `doctor` (from --bin, else `cargo run -q --
  doctor`); exit 1 with remediation print when critical grants missing.
- Step 2 suite: `OXDIVE_TEST_DISPLAY=1 cargo test -p oxdive e2e_
  -- --ignored --test-threads 1` (serialized — one display).
- Step 3 report: identity used (.app vs terminal), per-test results,
  final PASS/FAIL, exit code mirrors.
- Prefers `dist/*.app` contents binary when present and codesign
  -verifies; else cargo path; prints which identity applies.
- `set -euo pipefail`; resolved paths BEFORE cd (WI-0015 lesson);
  shellcheck-clean.

### 4. `.github/workflows/ci.yml` — dispatch-gated job
`granted-macos-e2e`:
`if: github.event_name == 'workflow_dispatch'`,
`runs-on: [self-hosted, macOS]`, steps = checkout + rust toolchain +
`bash packaging/macos/granted-check.sh`. Comment warns: do not
dispatch before a `granted` runner is enrolled.

### 5. `docs/macos-granted-runtime.md`
- Which TCC panes: Screen Recording, Accessibility, Input Monitoring.
- Terminal-identity caveat: cargo path binds grants to Terminal/iTerm.
- .app path: bundle.sh + codesign → stable identity.
- Runner enrollment how-to (label `macOS`+`self-hosted`, grants on the
  runner's GUI session — TCC consent is GUI-only).
- Expected PASS output + common failure table.

## ACs
1. `cargo check/test` clean on linux; e2e module unchanged on
   linux/windows.
2. `pointer_pos` compiles under `cargo check --target
   aarch64-apple-darwin` — or reasoned-verified if the toolchain is
   absent (xwin already proves msvc; darwin cross needs osxcross —
   check availability, else macos-latest CI leg verifies).
3. Script `bash -n` + shellcheck `-S error` clean; `--help` works
   without grants.
4. ci.yml job is workflow_dispatch-gated and never auto-runs
   (verified by grep).
5. Docs cover all three TCC panes + both identity paths.
6. Gates: fmt/clippy/deny green; workspace tests green.
