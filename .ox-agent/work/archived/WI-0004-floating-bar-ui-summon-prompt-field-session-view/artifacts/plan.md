# WI-0004 plan — floating bar UI

## S1 — `BarState` pure model + `UiOp`
- `ui/bar/state.rs`: `BarState{mode: Idle|Running, transcript:
  VecDeque<Line{kind,text}> (cap 500 drop-oldest), status,
  pending: Option<Pending{Review{i}|Ask{q}}>}`, `apply(UiOp)`.
- `UiOp`: `Chunk(String)|Status(SessionStatus)|Warn(String)|
  Review{index,oneshot<bool>}|Ask{q,oneshot<String>}`.
- Tests (red→green): ops land; cap eviction; pending set/resolved
  clears; status transitions.
- Gate: `cargo test -p oxdive bar::state` green.

## S2 — `BarUiSink` channel impl
- `ui/bar/sink.rs`: `BarUiSink{tx}` implementing `UiSink`;
  fire-and-forget ops via `try_send`/`force_send` (drop-oldest+warn,
  overlay-bridge pattern); `review`/`ask` enqueue + `oneshot` park;
  closed channel → `false`/`""`.
- Tests: ops land in rx; review resolves true/false via oneshot;
  closed channel → safe defaults; full channel drops oldest.
- Gate: tests green.

## S3 — `PromptInput` single-line field
- `ui/bar/input.rs`: `PromptInput{doc:String, caret:usize,
  selection:Range}` — `edit(range,text)` (single-line: \n truncates),
  `submit() -> Option<String>` (non-empty → Some + clears doc).
- `EntityInputHandler` impl: honest stubs (marked→None, unmark→noop,
  bounds_for_range = caret rect at range start).
- Tests: insert/backspace/caret move, multi-byte boundary safety,
  submit clears, empty submit → None, newline paste truncates.
- Gate: tests green.

## S4 — Bar window + summon
- `ui/bar/mod.rs` + `view.rs`: `open_shell(cx)` — normal
  `WindowOptions` (focus:true, centered ~640x auto); `BarView` renders
  transcript list, status chip, pending card (Approve/Reject), prompt
  row (PromptInput as focus handle child).
- Summon wiring: input-events reader `cx.spawn` task owns the leg —
  `Chord(0)` toggles `window.show()`/`hide()` + `cx.activate(true)`;
  Esc `on_action` hides.
- Display-gated test: `bar-probe` debug subcommand (same subprocess
  pattern as overlay-probe) — opens shell, injects UiOps, asserts
  BarState. Wayland + X11.
- Gate: probe green on both backends.

## S5 — Session spawn + stop
- Submit while Idle → spawn `run_session(cfg, text, BarUiSink,
  proxy_rx)` on std::thread (own tokio rt); `open_overlay` joins App;
  `mode=Running`; poller `cx.spawn` watches `done_rx` → `mode=Idle`.
- Stop button + `Chord(1)` from real leg → feed `Chord(1)` into the
  session proxy channel (shared halt path).
- Shell cfg from env: `OXDIVE_MODEL`/`OXDIVE_BASE_URL`/
  `OXDIVE_PROVIDER`/`OXDIVE_VISION`.
- Headless bare launch → `bar:false` message, exit non-zero.
- Gate: `oxdive` smoke — summon, prompt, transcript, stop; headless
  degrade message.

## S6 — gates + closeout
- fmt, clippy -D warnings (touched), deny, doc, full test,
  windows-core check (all new code stays linux-gated), spec_impact on
  outputs, PLAN.md tick at ship.

## Risks / deviations
- `EntityInputHandler` is the biggest unknown — bounds_for_range +
  focus plumbing need vendored-source verification during S3.
- `prompt row doubles as ask input` — pending-card routing: submit
  goes to the parked oneshot while `Pending::Ask` is live.
- Bar + overlay in one App: overlay opens per session (windows
  opened at session start live for session life — teardown via
  window close on session end; don't forget Task drop = cancel
  (WI-3): surface handles must be held by the session registry entry,
  not a local).
