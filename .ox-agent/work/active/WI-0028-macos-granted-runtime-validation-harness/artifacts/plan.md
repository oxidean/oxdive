# WI-0028 plan — macOS granted-runtime validation harness

## S1 — e2e macOS arm (code)
1. `main.rs:15` — cfg widen `any(linux, windows, target_os = "macos")`.
2. `e2e.rs` — `#[cfg(target_os = "macos")] pointer_pos()`:
   CGEventSource CombinedSessionState → CGEvent::new → .location() →
   i32 trunc. Update the module header comment (macOS paragraph).
3. Verify: `cargo check` (linux), `cargo test -p oxdive e2e_`
   registration unchanged on linux; attempt `cargo check --target
   aarch64-apple-darwin` — if std absent, note it and rely on the
   check-macos-native CI leg.
   AC1, AC2.
## S2 — harness script + CI job + docs
4. `packaging/macos/granted-check.sh` per spec contract 3; `bash -n` +
   shellcheck locally; `--help` path test.
5. `ci.yml` `granted-macos-e2e` dispatch-gated job.
6. `docs/macos-granted-runtime.md` per contract 5.
   AC3, AC4, AC5.
## S3 — gates + tech-stack note
7. Full gate sweep: fmt, clippy -D warnings, workspace tests, deny,
   doc; windows-core check unaffected.
8. Append granted-runtime note to tech-stack.md (harness + dispatch
   job + runner enrollment pointer).
   AC6.
## Commit order
- `feat(macos): granted-runtime validation harness (WI-0028)` —
  e2e arm + script + ci job + docs in one commit (small surface).
- `docs:` commit for tech-stack note if it lands separately.
