---
covers:
  - crates/oxkite/src/testkit.rs
  - crates/oxkite/src/e2e.rs
  - crates/oxkite/src/session.rs
  - crates/oxkite/src/main.rs
  - .github/workflows/ci.yml
  - .ox-agent/context/standards/tech-stack.md
---

# WI-0030 — Spec: CI e2e suite — scripted session loop + live-model leg under virtual displays

## Intent

Turn the manually-verified Ninfer smoke path into permanent automated coverage:
a scripted `Session` drives the real `SessionLoop` against the real
`LinuxComputer`/`WindowsComputer` under a virtual display in CI, asserting real
frame bytes in journaled observations, gate-held actuation, and physical pointer
deltas. A non-blocking live-model leg exercises the shipped `oxkite run` against
a GHA-hosted ollama service.

## ADRs of record

- `e2e-harness-home` — in-crate `#[cfg(test)] pub(crate) mod testkit`
- `e2e-gate-scripted-review` — scripted decision-sequence `UiSink` with a
  `ReviewRequest` journal
- `e2e-ci-layout` — `e2e_` prefix on `#[ignore]`d tests; serialized
  `--test-threads 1` name-filtered run inside the existing display step;
  wiremock leg runs as an ordinary test
- `e2e-cross-os-matrix` — `cfg(any(linux, windows))`; macOS keeps degrade
  asserts
- `e2e-live-model-leg` — `continue-on-error` ollama service + `qwen3:4b`, thin
  liveness asserts

## Contracts

### 1. `src/testkit.rs` — shared scripted-session harness (cfg(test), crate-private)

Extracts the test module's machinery into a reusable, e2e-consumable shape:

- `ScriptedSession` — `new(Vec<Vec<Event>>)` and `timed(Vec<(u64, Vec<Event>)>)`
  ctors (unchanged semantics: `prompt()` pops the next wave into the events
  channel, delays spawn), returning `(Self, Arc<Journal>)`.
- `Journal` — `prompts: Mutex<Vec<PromptRecord>>`, `steers`, `cancelled`.
  `PromptRecord` gains the observation facts the e2e asserts on:
  `has_frame: bool`, `frame_w: u32`, `frame_h: u32`, `has_ax: bool`
  (captured from `Prompt.observation` — the journal currently keeps only
  text+summaries, which is why this is an extraction not a reuse).
- `ScriptedUi` — `UiSink` impl: `review()` pops scripted `bool`s from a
  `VecDeque` (**default `false` when drained** — a missed script entry
  fails closed, never silently approves), journals every `ReviewRequest`
  (`index`, action clone); `ask()` returns a scripted answer; `status`/`warn`
  journal too. The `ReviewRequest` journal is the gate-coverage surface.
- `SessionInput` builders stay as today (callers make channels) — testkit adds
  `SessionInput::none()` convenience only if call sites repeat the
  `Default::default()` pattern ≥3 times (probably true — session.rs tests +
  e2e).

`session.rs`'s test module re-imports from `testkit` — no behavioral change to
the existing 140+ tests beyond the `use` path.

### 2. `src/e2e.rs` — scripted session e2e module (cfg(all(test, any(linux, windows))))

`#[ignore = "...— OXKITE_TEST_DISPLAY=1"]` + `display_on()` env early-return,
mirroring `computer/linux/mod.rs`'s `display_tests` convention. Suite:

- **`e2e_scripted_session_moves_pointer_with_real_frames`** — the load-bearing
  test. Script wave 1: `ActionBatch[Move{Point on-screen}, Done{summary}]`
  ... actually `Done` is an `Event`, not an `Action` — waves are
  `vec![Event::ActionBatch(batch), Event::Done{..}]` shapes per the existing
  session tests' vocabulary. Assert:
  1. `run()` returns `Ok(SessionStatus::Done)`;
  2. journal's first `PromptRecord.has_frame == true` with `w/h > 0` —
     **this assert cannot pass on WSLg** (XWayland has no framebuffer) which is
     precisely why it must run under xvfb CI;
  3. `ui.reviews` journal has ≥1 entry for the `Move` action before the
     pointer moved — gate held it;
  4. physical pointer delta verified out-of-process: `xdotool
     getmouselocation` on linux, enigo's location on windows (no xdotool
     there) — parse `--screen` position, assert ≈ target ±2px.
- **`e2e_review_denial_blocks_actuation`** — scripted sink answers `false`;
  assert `run()` still reaches `Done`, the pointer never moved, and the
  journal shows the review was asked.
- **`e2e_ax_only_observation`** — loop with `vision:false`; assert
  `has_frame == false` on every prompt && `has_ax ⇒ caps.ax` (a live
  at-spi bus can return an *empty* tree, so `has_ax` itself can't be
  hard-asserted — the enforceable direction is that a tree implies the
  leg existed). Decouples the suite from WI-0018's observe-degrade fix.
- **`e2e_steer_mid_run`** (cheap — `texts` channel already exists): a scripted
  text lands between waves; assert `journal.steers` got it.

All e2e tests serialize via `--test-threads 1` (single-display pointer
contention; the CI invocation carries the flag — the code does not need
`serial_test`).

### 3. Wiremock provider leg — ordinary test, no display gate

A `CompatProvider`-against-wiremock e2e lives as a normal `#[tokio::test]`
(non-ignored, in `provider/compat` tests or `e2e.rs` unignored sibling):
scripted SSE/chat-completions responses emitting `tool_calls` → asserts the
loop classifies `ToolCalls` mode, executes, reaches `Done`. No display, no
`OXKITE_TEST_DISPLAY` — runs in `cargo test --workspace` everywhere.

### 4. `ci.yml` wiring

- linux job, after `substrate display tests`: add
  `xvfb-run -a cargo test -p oxkite e2e_ -- --ignored --test-threads 1` inside
  the existing `dbus-run-session` wrapper (same at-spi boot; second xvfb
  instance ~2s).
- `check-windows-native`: add `OXKITE_TEST_DISPLAY=1 cargo test -p oxkite e2e_
  -- --ignored --test-threads 1` step — hosted runners have interactive
  desktops.
- `check-macos-native`: unchanged (degrade asserts already run there).
- New job `e2e-live` (linux), `continue-on-error: true`:
  `services: ollama: { image: ollama/ollama, ports: [11434] }` → health-wait →
  `curl /api/pull` for `qwen3-vl:4b` (a VL tag — `--vision` image parts
  need a vision model; `qwen3:4b` is text-only) → `cargo build` →
  `xvfb-run -a ./target/debug/oxkite run --base-url
  http://localhost:11434/v1 --model qwen3-vl:4b --vision "<task>"`
  (flags — `cmd_run` doesn't read `OXKITE_BASE_URL`/`OXKITE_MODEL`).
  Asserts: exit 0 and log contains `mode: ToolCalls` + `[status] Done`
  (the ConsoleSink status format — a bare `Done` grep can match summary
  text). Never asserts model correctness.

### 5. Docs

`tech-stack.md` gains an `## e2e testing` entry: the OXKITE_TEST_DISPLAY
convention, the `e2e_` prefix contract, why WSLg can't run it locally, and the
runbook for a local X server.

## Acceptance criteria

1. `cargo test -p oxkite e2e_ -- --ignored` under `OXKITE_TEST_DISPLAY=1` on a
   real X display runs ≥4 tests: done-reaching scripted loop with real frame
   bytes asserted, gate-review journal asserted pre-actuation, pointer delta
   verified out-of-process.
2. Review-denial path proven: scripted `false` ⇒ action never executes,
   session still completes.
3. Suite is serialized and self-contained — passes on `ubuntu-latest` under
   the existing xvfb+dbus environment with no new apt deps.
4. Windows leg runs the same `e2e_` filter natively on `windows-latest`.
5. `e2e-live` job exists, is `continue-on-error: true`, pulls qwen3:4b, runs
   `oxkite run` under xvfb, reports green/annotation on liveness.
6. `cargo test --workspace` (ungated) still green — testkit extraction is a
   pure move; wiremock leg adds ≤ ~10s.
7. Existing `#[ignore]` substrate tests unchanged and still run under the
   unfiltered `--ignored` invocation.

## Non-goals

- Wayland e2e (needs nested compositor — follow-up if portal leg matures)
- macOS session e2e (TCC ceiling — degrade asserts already cover)
- Model-correctness evaluation (live leg asserts liveness, never answers)
- Bar/GPUI e2e (bar-probe stays manual; the loop is the surface under test)
