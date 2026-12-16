# WI-0030 ship readiness — CI e2e suite

## Release notes

- New `testkit` module: extracted session test doubles (ScriptedSession/ScriptedUi/journals) + ObsFacts observation journaling — shared by session unit tests and e2e.
- New `e2e` module: four `#[ignore]`+`OXDIVE_TEST_DISPLAY`-gated tests exercising the real session loop on a live display — real-frame pointer move, review-denial blocking, ax-only observation, mid-run steer.
- New wiremock provider e2e (`compat/tests.rs`): real HTTP through CompatProvider, pins ToolCalls classification, runs without a display.
- CI: linux e2e leg under `xvfb-run` (serialized, `timeout 300`); windows leg gets the same filtered serialized form; new `e2e-live` job runs `oxdive run` against a real `qwen3-vl:4b` via an ollama service container (continue-on-error, greps `mode: ToolCalls` + `[status] Done`).
- Spec promoted to `context/specs/ci-e2e-suite-scripted-session-loop-live-model-le.md`; runbook in `tech-stack.md`.

## Rollout evidence

- Gates on c80d0b7: fmt, clippy -D warnings, 257 tests (12 ignored), cargo deny, doc, x86_64-pc-windows-msvc check — all pass.
- Local real-display run (WSLg): 3/4 e2e tests pass; frames test fails on capture blindness — the documented xvfb rationale. First CI run under xvfb is the real proof for that leg.
- Live leg is informational (continue-on-error) — it cannot block CI.

## Rollback

- `git revert c80d0b7 8c78bdb` (review fixes, implementation) — analysis commit afb6409 can stay or ride the same revert.
- Zero runtime blast radius: all changes are additive test modules + new CI legs; nothing in shipped binary paths changed.
