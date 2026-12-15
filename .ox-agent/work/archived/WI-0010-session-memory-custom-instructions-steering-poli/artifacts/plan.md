# Implementation plan — WI-0010

Spec: `artifacts/spec.md`. ADRs: `mid-run-steering`,
`custom-instructions`, `session-memory`. Three sub-features landing as
independent stages — each self-verifying.

## S1 — `SessionInput` + steer queue

- `session.rs`: `pub struct SessionInput {events, texts}`;
  `SessionLoop::new(..., input)`; `texts` field + `next_text` pend
  helper; `select!` arm → `ui.chunk("> {t}")` + `session.steer(t)`
  (warn on Err).
- `main.rs`: `run_session_with_sink` param → `SessionInput`; both
  call sites updated.
- `ui/bar/shell.rs`: `proxy_*` retype to `String`; submit-while-running
  → `try_send` (replace warn); full → warn.
- Tests (loop harness): steer ordering FIFO, steer-during-held,
  steer-while-paused, closed channel → loop still ends on provider Done,
  full queue → warn (ScriptedSession + FakeComputer + journal asserts).
- Gate: `cargo test -p oxdive session` green.

## S2 — `instructions.rs` + provider injection

- New module: `resolve_instructions(cwd)`, file loading, concat, trim,
  16k cap + marker. Unit tests: missing files → `""`, each location,
  merge order+separator, cap.
- `run_session_parts` + `shell_cfg`: non-empty → `extra["instructions"]`.
- compat `mod.rs`: append `## User instructions` section.
- devin-cloud: create `prompt` = instructions block + task when extra
  set (unit test on body building — factor body-build into a helper
  for testability).
- Gate: tests + wiremock body assertion in compat tests.

## S3 — `memory.rs` + `MemorySink` + CLI

- `MemorySink<U: UiSink>` tee; header/footer/event lines jsonl;
  `sessions_dir()` XDG data; 0700/0600 perms; `gc_sessions` newest-50;
  `list_sessions` + `read_session`.
- `run_session_parts`: wrap sink unconditionally (bar + console both
  get memory).
- `main.rs`: `sessions list` / `sessions show <id>` subcommands.
- Tests: tee writes lines, footer on Done/Failed, GC count, list/show,
  perms bits (unix).
- Gate: `cargo test -p oxdive memory` + `oxdive sessions list` smoke.

## S4 — integration + gates

- Full sweep: fmt, clippy `-D warnings`, workspace tests, deny, doc,
  windows-core check.
- `oxdive run --provider devin-cloud` + compat wiremock: instructions
  visible in create/system bodies.
- Commit `feat: WI-0010 …`.

## S5 — stage outputs

tdd output → collect → `implementation` run → output → collect.

## Deviations

- `SessionInput` may live in `session.rs` directly (one-line struct)
  rather than its own file — decide at write time; spec covers both.
- Memory id format: timestamp+nanos keeps zero deps; a `ulid`/`uuid`
  dep is a valid swap if already in tree (it's not — timestamp it is).
