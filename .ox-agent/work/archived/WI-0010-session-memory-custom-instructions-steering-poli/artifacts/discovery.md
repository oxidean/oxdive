# Discovery — WI-0010: session memory + custom instructions + steering polish

## Intent (PLAN.md WI-10)

"Session memory + custom instructions + steering polish — steer-mid-run
queue, Esc×2". Three sub-features sharing the "session quality-of-life"
theme.

## Existing seams (verified in code)

### Steering — half-plumbed already

- `shell.rs:216` creates `proxy_tx`/`proxy_rx` (mpsc, cap 64) and passes
  `Some(proxy_rx)` into `run_session_with_sink` — but **nothing consumes
  it**: `run_session_with_sink` → `run_session_parts` wires only
  `input_events` (substrate `InputEvent` leg).
- `shell.rs:192` literally marks the scope: `"session running — mid-run
  steering lands in WI-0010"` on submit-while-running.
- The channel is typed `mpsc::Receiver<InputEvent>` — steer text needs
  either a new `InputEvent::Text(String)` variant (substrate enum,
  oxdive-core change) or a second `mpsc<String>` channel alongside
  `input_events`. `SessionLoop`'s `select!` already multiplexes
  `rx.recv()` + `next_input()` — adding a third arm is mechanical.
- `session.steer(text)` exists and is journaled/tested; Esc×2
  (Chord(1) → cancel → halt) already works end-to-end — "polish" here
  is the steer queue, not the stop path.
- Open semantics: steer while a batch is mid-review? While paused
  (takeover)? Queue order is FIFO via the bounded channel — fine.

### Custom instructions — no surface yet

- Compat builds `SYSTEM_PROMPT` + optional `JSON_MODE_ADDENDUM` +
  `GUIDE_MODE_ADDENDUM` (mod.rs:240–247). An instructions block is one
  `push_str` away, sourced from `SessionCfg.extra["instructions"]`.
- ACP side: instructions could prepend to the first prompt or ride the
  ACP session's own mechanisms — provider-specific, keep it compat-only
  for WI-10? (devin-cloud prepends to task text — easy too.)
- File conventions to decide: global `~/.config/oxdive/instructions.md`
  + repo-local `.oxdive/instructions.md` (AGENTS.md pattern).

### Session memory — greenfield

- Nothing persists today. Natural home: `~/.local/share/oxdive/sessions/<id>.json`
  (XDG data dir) holding `{task, provider_id, started_at, transcript
  entries, final status}` — enough for `oxdive sessions list|show` and
  a future `--resume`.
- The bar's `UiSink` already sees every event — a `MemorySink`
  wrapper (tee pattern) captures the transcript without touching
  SessionLoop internals.
- `CompatSession` history could also persist for true resume — that's
  heavier; probably WI-10 = transcript memory only, resume = follow-up.

## Design questions for brainstorm

1. **Steer transport** — `InputEvent::Text` variant vs a second channel.
   `InputEvent` is the substrate enum (Chord/Activity); text feels
   misplaced there but the channel is already plumbed through
   `run_session_with_sink(cfg, task, overlay, sink, Some(proxy_rx))`.
   Alternative: change `run_session_with_sink`'s param to a small
   `SessionInput { events: Option<Receiver<InputEvent>>, texts:
   Option<Receiver<String>> }` struct — cleaner types, one signature
   churn. A new `InputEvent::Text` avoids signature churn but overloads
   a substrate enum with UI concerns (that enum also carries bar-level
   proxy events — it's arguably already session-input not raw-substrate).
2. **Steer-while-held semantics** — batch under review + steer arrives:
   queue behind the review decision or steer immediately? SkyDive
   steers anytime; gate decisions stay blocking.
3. **Instructions scope** — compat-only vs all providers; file locations
   + precedence (repo-local overrides global? concatenate?).
4. **Memory scope** — transcript tee vs provider-history resume;
   retention (count/size cap); CLI surface (`oxdive sessions list`,
   `show <id>`); memory on error paths.
5. **Steer visibility** — does the bar echo steered text into the
   transcript (`user_submit` already echoes; provider may also echo —
   dedupe concern, compat currently echoes user text as its own turn).

## Test strategy

- Loop-level: `ScriptedSession` + `FakeComputer` harness (WI-6 pattern)
  with a `mpsc` text channel — assert steer order, steer-while-held,
  steer-while-paused.
- Memory tee: unit-test the sink wrapper (file written, cap honored).
- Instructions: compat request-body test via wiremock (system message
  contains merged text); file-loading unit tests (missing file → empty).

## Risks

- `run_session_with_sink` signature churn touches the bar caller —
  small.
- Instructions injection into ACP providers is provider-dependent —
  keep scope compat + devin-cloud prepend.
- Transcript persistence captures provider output incl. possible
  secrets — file perms 0600 + no-key-leak note (memfiles under XDG).
