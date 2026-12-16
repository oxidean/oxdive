# WI-0030 discovery — CI e2e suite for display-gated session verification

## Trigger

Ninfer smoke test (this session) proved the live loop works end-to-end on a real
provider, but WSLg's XWayland has no framebuffer — the box cannot produce a real
frame, so vision was untestable and `observe()`'s capture error silently dropped
the AX tree too (WI-0018). CI under `xvfb-run` *does* have a real framebuffer:
`capture_returns_a_frame` is green there today. WI-0030 builds the suite that
turns that fact into systematic session-level coverage.

## Existing seams (verified against code)

- **`SessionLoop<C, O, U>`** (`crates/oxdive/src/session.rs:183`) — generic over
  `Computer`, `Overlay`, `UiSink`; constructor takes `Box<dyn Session>` plus
  `SessionInput` (`events` + `texts` mpsc channels). Full injection, no seams
  needed.
- **`ScriptedSession`** (`session.rs:696`, inside `#[cfg(test)] mod tests`) —
  replays scripted `Event` waves per `prompt()`, supports `(delay_ms, wave)`
  timing, journals prompts `(text, result-summaries)`, steers, cancels via a
  shared `Arc<Journal>`. Private to the test module today — extraction to a
  shared in-crate testkit is the work, not new machinery.
- **`UiSink`** (`session.rs:115`) — `review(&ReviewRequest) -> bool`, `ask`,
  `chunk`, `status`, `warn`. An auto-approving scripted sink is ~10 lines; a
  deny/recording sink equally so.
- **`FakeComputer`/`FakeOverlay`** (`oxdive_core::fake`) — existing
  non-display doubles used by the current 140+ session tests.
- **Display-test convention** (`computer/linux/mod.rs:211-288`,
  `macos/mod.rs:255,293`, `ui/bar/shell.rs:447`, `provider/{acp,devin_cloud}.rs`)
  — `#[ignore = "needs a real X display — OXDIVE_TEST_DISPLAY=1"]` + an env-var
  early-return guard (`display_on()`), per the substrate-testing ADR.
- **CI leg** (`.github/workflows/ci.yml:42-46`) — `substrate display tests`
  already runs `OXDIVE_TEST_DISPLAY=1 dbus-run-session -- sh -c
  'at-spi-bus-launcher --launch-immediately & sleep 2; xvfb-run -a cargo test -p
  oxdive -- --ignored'` on ubuntu-latest with `xvfb dbus-x11 at-spi2-core
  xdotool` installed. Any new `#[ignore]`d test in `-p oxdive` is picked up for
  free; a separate named step costs ~10 lines of yaml.
- **`xdotool`** — already in the CI dep list; `xdotool getmouselocation` gives
  an out-of-process pointer-position assertion (stronger than enigo's own
  query, which could share a bug with the move path).
- **Headless session runner** — `oxdive run` constructs the real loop against
  `HostComputer` + `NullOverlay` degrade; the live-model leg can drive the
  shipped binary directly under xvfb.

## What the Ninfer smoke proved manually (the coverage to automate)

1. Session lifecycle: probe → mode classify → observe→prompt→parse→execute →
   `Done`.
2. Safety gate hold → `review` → approve → `run_approved` → real pointer move
   (verified `(200,200)` via direct XTest on the live session).
3. Bounds validation refusing an off-screen target.
4. GPUI overlay opening on the real display.

Items 1-3 map directly onto a scripted session e2e; item 4 stays manual/bar-level.

## Findings that shape the design

- **WSLg blindness is environmental, not a code path.** The suite must assert
  *real frame bytes* reached the journaled prompt (`obs.frame` non-empty,
  dimensions > 0) — that assert is impossible on this dev box and green under
  xvfb, which is exactly the point.
- **`observe()` propagates capture failure before returning AX** (WI-0018) —
  e2e scripts should include an ax-only observation scenario so coverage
  doesn't silently depend on the WI-0018 fix landing first.
- **Screenshot/cursor_position are hollow no-ops** (WI-0019) — the e2e must not
  assert image data *in results*; only in the *next prompt's* observation.
- **CI already pays the xvfb/dbus setup cost** — marginal cost of more
  `#[ignore]`d tests in `-p oxdive` is zero; they also run under the same
  at-spi bus, so AX-path e2e is possible.
- **Windows runner has a real display**; macOS runner cannot get TCC grants
  (SIP) — the scripted e2e is compile-gated to linux+windows, macOS keeps
  degrade asserts.

## Open questions for brainstorm

- Harness home: extract `ScriptedSession` to `src/testkit/` (cfg(test),
  crate-wide), move to `oxdive-core::fake` (public test-support API), or
  per-file duplication.
- Review-gate satisfaction: auto-approve sink vs scripted decision sequences
  (approve-first vs deny-then-approve coverage).
- CI shape: same step, separate named step, or separate job; where the
  wiremock-provider leg fits.
- Live-model leg: GHA `services:` ollama vs `docker run` step; model choice
  (must tool-call; small); gating (continue-on-error, schedule, label).
- Whether `cargo test -p oxdive -- --ignored` ordering/hang risks need a
  `--test-threads 1` or per-test timeout convention (macOS leg already uses
  `--test-threads 1`).
