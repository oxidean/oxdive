# WI-0028 ship readiness — macOS granted-runtime validation harness

## What ships
- `e2e.rs` — macOS `pointer_pos` arm (`CGEventSource` → `CGEvent::new`
  → `.location()`, out-of-band from enigo write path); `mod e2e` cfg
  widened to macos; header comment updated.
- `packaging/macos/granted-check.sh` — doctor preflight (exit 1 on
  missing critical grants) → serialized e2e suite → PASS/FAIL report;
  prefers codesigned `dist/Oxdive.app`, cargo/terminal fallback.
- `ci.yml` — `granted-macos-e2e` job, `workflow_dispatch`-only on
  `[self-hosted, macOS]` (+ the `on:` trigger it needs to ever run).
- `docs/macos-granted-runtime.md` — TCC panes, dual identity paths,
  runner enrollment, failure table.
- `tech-stack.md` — harness + runner notes.

## Evidence
- All 6 spec ACs verified; CGEvent API checked against vendored
  core-graphics 0.25 signatures.
- shellcheck -S error clean; `bash -n` clean; `--help` verified.
- Gates: fmt/clippy/7 suites/deny/doc/windows-core green.
- In-review fix: added `workflow_dispatch` to `on:` — the gated job
  was otherwise unschedulable.
- macOS compile verification rides the `check-macos-native`
  `cargo test --workspace` leg (cfg(test) module compiles there);
  local darwin cross is impossible without osxcross — documented.

## Rollback
- Revert `efad36a` + `f61712a`. Harness is additive — nothing shipped
  changes behavior on any platform; the CI job never auto-runs.

## Gate
Human ship gate per workflow — IN request filed on collect.
