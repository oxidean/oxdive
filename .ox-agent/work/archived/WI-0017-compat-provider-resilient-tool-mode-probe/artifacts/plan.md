# WI-0017 plan — resilient tool-mode probe

## S1 — ProbeOutcome + ladder + classify tests (red→green)

- `enum ProbeReason { RejectedToolChoice, Unreachable, NoToolCalls }`
  + `struct ProbeOutcome { mode: Mode, reason: Option<ProbeReason> }`,
  module-private in `compat/mod.rs`.
- `probe()` rewritten as the ladder:
  - build the probe `ChatRequest` once; clone with
    `tool_choice: None` for the fallback attempt.
  - 4xx on the required attempt → ONE fallback attempt (no further
    retries; a 4xx endpoint is alive, just schema-narrow).
  - transport error / 5xx → attempts at 0/2s/5s via `tokio::time::sleep`;
    exhausted → `(JsonPrompt, Unreachable)`.
  - 200 + tool_calls → existing batched-parse classification
    (one malformed-args retry preserved → `PerActionTools`).
  - 200 + no tool_calls → `(JsonPrompt, NoToolCalls)` — but if this
    happens on the *required* attempt, the 4xx-fallback does not
    fire (prose != schema rejection); it fires only for 4xx.
    Fallback attempt returning prose → `(JsonPrompt, NoToolCalls)`,
    and `RejectedToolChoice` is recorded when the required attempt
    got 4xx AND the fallback yielded no tools.
- `CompatSession::new(http, cfg, outcome)` — signature widens;
  announcements per spec §Mode announcement; `mode: probing…`
  chunk emitted by `probe()` needs the session tx — instead:
  `start()` emits `Chunk("mode: probing…")` itself when a retry
  happens (probe reports attempts via a `&Sender<Event>` param or
  returns `retried: bool`; simplest: probe takes `tx` for the
  interim chunk — it's already the announce pattern).
- Red→green: wiremock tests for AC1–AC4 first (they fail against the
  one-shot probe), then implement the ladder.

## S2 — tool_mode override + announcements (red→green)

- `CompatCfg.tool_mode: ToolMode` —
  `enum ToolMode { Auto, ToolCalls, JsonPrompt }` parsed from
  `extra["tool_mode"]` (string; invalid → warn once via eprintln +
  `Auto`; spec AC6).
- `CompatProvider::start`: `Auto` → `probe()`; `ToolCalls` →
  `(BatchedTools, None)` + pinned flag; `JsonPrompt` →
  `(JsonPrompt, None)` + pinned flag. `CompatSession::new` takes an
  extra `pinned: bool` for the `(pinned)` suffix.
- Tests: AC5 (zero probe requests via `received_requests` count),
  AC6 (bogus value → probe runs).
- Keep spec text and code honest: `toolcalls` pins BatchedTools.

## S3 — wire-shape asserts + gate sweep + commit

- Assert in AC1's test that the fallback request body has NO
  `tool_choice` key (check `received_requests` body JSON — spec's
  wire-hygiene requirement).
- `cargo fmt`, `clippy -D warnings`, `cargo test --workspace`,
  `cargo deny check`, `cargo doc -p oxdive-core --no-deps`,
  `cargo check -p oxdive-core --target x86_64-pc-windows-msvc`.
- `cargo xwin check -p oxdive --target x86_64-pc-windows-msvc`
  (bin crate touches only provider internals — cheap sanity).
- Commit + push; CI exercises the real legs.

## Files

- `crates/oxdive/src/provider/compat/mod.rs` — ladder, ToolMode,
  announcements
- `crates/oxdive/src/provider/compat/wire.rs` — no changes expected
  (Option skip already correct — verify in S3's assert)
- `crates/oxdive/src/provider/compat/tests.rs` — AC1–AC7 wiremock
  sequences + pin tests
- `crates/oxdive/src/main.rs` — no changes expected (`--set` extras
  already flow through)
