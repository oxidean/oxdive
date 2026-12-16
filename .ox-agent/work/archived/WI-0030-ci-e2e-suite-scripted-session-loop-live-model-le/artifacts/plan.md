# WI-0030 — Implementation plan

## S1 — testkit extraction (red→green)

Extract `ScriptedSession`, `Journal`, `UiJournal`, and the scripted `UiSink`
from `session.rs`'s `#[cfg(test)] mod tests` into
`crates/oxdive/src/testkit.rs` (`#[cfg(test)] pub(crate) mod testkit` declared
in `main.rs`/`lib` root of the bin crate).

- `Journal::PromptRecord` gains observation facts: `has_frame`, `frame_w`,
  `frame_h`, `has_ax` — captured in `prompt()` from `p.observation`.
- `ScriptedUi`: `review()` pops `VecDeque<bool>` decisions (default `true`),
  journals `ReviewRequest`s; `ask()`/`status()`/`warn()` journal.
- session.rs test module swaps its definitions for `use crate::testkit::*` —
  the move must keep all existing tests green unchanged (pure refactor gate).
- TDD shape: extraction itself is the refactor; existing tests are the green.

Files: `crates/oxdive/src/testkit.rs` (new), `crates/oxdive/src/session.rs`
(test mod imports), `crates/oxdive/src/main.rs` (mod decl).

## S2 — linux scripted e2e (the load-bearing suite)

`crates/oxdive/src/e2e.rs` — `cfg(all(test, any(target_os="linux",
target_os="windows")))`, `#[ignore]`+`OXDIVE_TEST_DISPLAY` convention.

1. `e2e_scripted_session_moves_pointer_with_real_frames`:
   `HostComputer::detect()` (alias per OS) + `NullOverlay` degrade +
   `ScriptedUi` (approve-all) + script
   `[ActionBatch[Move{on-screen point}], Done{summary}]` with `vision: true`.
   Asserts: `Ok(Done)`; `PromptRecord.has_frame && w,h>0`; reviews journal has
   the `Move` `ReviewRequest` **before** the move; pointer delta via
   `xdotool getmouselocation` (linux) / enigo location (windows) ±2px.
   Pick the on-screen target from `obs.displays` bounds — never hardcode
   (xvfb is 1280x720-ish; the smoke's off-screen refusal taught that).
2. `e2e_review_denial_blocks_actuation` — scripted `[false]` decisions;
   assert Done, zero pointer delta, review asked.
3. `e2e_ax_only_observation` — `vision:false`; `has_frame==false`,
   `has_ax` matches bus presence.
4. `e2e_steer_mid_run` — timed wave + `texts` send; assert `steers` journal.

Gate: `OXDIVE_TEST_DISPLAY=1 xvfb-run -a cargo test -p oxdive e2e_ --
--ignored --test-threads 1` green on CI; skipped silently on WSLg.

## S3 — wiremock provider leg (ordinary test)

`provider/compat` tests (or `e2e.rs` unignored sibling — decide at impl by
where `CompatProvider` construction is cleanest): wiremock serves a scripted
chat-completions `tool_calls` response → real `SessionLoop` + `FakeComputer`
→ assert `Done`, executed actions, `ToolCalls` mode classification.

Gate: plain `cargo test --workspace` green — no display, no ignore.

## S4 — CI wiring + docs

- `ci.yml` linux job: append serialized e2e invocation inside the existing
  `dbus-run-session` block (reuse the at-spi boot; second xvfb is cheap).
- `check-windows-native`: add `OXDIVE_TEST_DISPLAY=1 cargo test -p oxdive
  e2e_ -- --ignored --test-threads 1`.
- `e2e-live` job: `services.ollama` + pull `qwen3:4b` + `cargo build` +
  `xvfb-run -a oxdive run --vision`, `continue-on-error: true`; assert exit 0
  + `Done` in output.
- `tech-stack.md` e2e section: convention, prefix, WSLg caveat, runbook.

## Sequencing

S1 → S2 (needs testkit) ∥ S3 (independent) → S4 (CI consumes the tests).
Each stage ends with `cargo fmt` + clippy + full workspace test green.

## Rollback

Pure additive test surface + one refactor; revert removes the files and
restores session.rs's inline test module. No production-path changes.
