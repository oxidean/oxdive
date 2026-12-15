# Plan — WI-0006

Spec: `artifacts/spec.md`. Decisions: session-loop-ownership,
results-channel, compat-tool-surface, compat-transport.

## S1 — core `Prompt.results` + `TurnResult`

- `oxdive-core/src/provider.rs`: add `TurnResult {call_id, ok, error,
  summary}` (serde) + `Prompt.results: Option<Vec<TurnResult>>`; update
  `Prompt` doc; fix existing `Prompt{..}` constructions (bin stubs).
- Tests: serde round-trip of TurnResult; existing tests keep passing.
- Gate: `cargo test -p oxdive-core` green.

## S2 — compat wire + tools + SSE + history (no session logic)

- `provider/compat/wire.rs`: request/response/tool/SSE serde models.
- `provider/compat/tools.rs`: `computer_tool()` via `schema_for!` +
  `per_action_tools()` (~15 thin defs) + `parse_tool_calls(mode, calls)
  -> Result<Vec<ActionBatch>>` + `extract_json_actions(content)`.
- `provider/compat/sse.rs`: `SseDecoder` incremental parser —
  `feed(&[u8]) -> Vec<SseEvent>`; index-keyed `tool_calls` merge.
- `provider/compat/history.rs`: `compact(messages, cfg)` — strip old
  images, max_turns, max_context_chars.
- Tests (hermetic): SSE split-delta reassembly, `[DONE]`, comments,
  CRLF; tool-call parse in both modes; JSON-brace extraction +
  malformed; compaction rules.
- Gate: `cargo test -p oxdive compat::` green.

## S3 — `CompatProvider`/`CompatSession`

- `provider/compat/mod.rs`: `CompatProvider::start` (builds client,
  applies api_key_env/headers/base_url/extra knobs) →
  `CompatSession{messages, mode: probe(), streaming, events}`.
- `probe()` per ADR matrix; `prompt()` appends tool-results + user
  parts (text + optional frame data-URL when `extra["vision"]`), issues
  completion (SSE w/ fallback), translates calls→`Event::ActionBatch`,
  content→`Chunk`, Done action→`Done`; `steer`/`cancel`/`take_events`.
- Tests (wiremock): auth header, custom headers, probe→mode selection,
  batched tool_call→batch, SSE 400→non-stream retry, results→
  `role:"tool"` echo, cancel mid-stream.
- Gate: `cargo test -p oxdive compat::` green w/ wiremock.

## S4 — `SessionLoop` + console UI sink + `oxdive run`

- `session.rs`: `SessionLoop::run(task)` full cycle per spec
  (observe→prompt→events→executor→gate→resubmit→results→repeat;
  Esc×2→cancel+halt; takeover→pause/resume; AskUser→steer; dropped→
  log+continue).
- `ui/console.rs` (thin): review prompt y/n, ask_user readline, chunk
  print — the WI-6 interim surface (real UI = WI-3/4).
- `main.rs`: `run` subcommand → detect `LinuxComputer`, caps check,
  build provider from flags, `SessionLoop::run`.
- Tests: FakeComputer + scripted `Session` (core test-support style
  fake in bin test module): full review→approve→resubmit cycle;
  Esc×2→cancel+halt; takeover pause; denied→dropped surfaced;
  AskUser→steer. Env-gated `#[ignore]` live-Ollama smoke test.
- Gate: `cargo test -p oxdive` green; `cargo run` smoke on `run --help`.

## S5 — drift fix + gates

- `providers.md`: Go SDK names → Rust (`reqwest`; ACP SDK/`rmcp` notes
  stay accurate).
- Full gate: fmt / clippy `-D warnings` / `deny check` / `doc` /
  `cargo test --workspace` / `cargo check --target x86_64-pc-windows-
  msvc -p oxdive-core`.

## Dependencies

S1 → S2 → S3 → S4 → S5 strictly sequential (each builds the prior's
API). wiremock added as dev-dep in S3.
