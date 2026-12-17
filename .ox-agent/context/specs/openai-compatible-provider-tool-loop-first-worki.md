---
covers:
  - crates/oxkite-core/src/provider.rs
  - crates/oxkite/src/provider/**
  - crates/oxkite/src/session.rs
  - crates/oxkite/src/main.rs
  - crates/oxkite/Cargo.toml
  - .ox-agent/context/research/providers.md
---
# Spec — WI-0006: OpenAI-compatible provider + tool loop → first working agent

Decisions: `session-loop-ownership.md`, `results-channel.md`,
`compat-tool-surface.md`, `compat-transport.md` (+ `provider-spi.md`
amendment, `gate-ownership.md`, `executor-dispatch.md`).

## Scope

In:

1. **Core contract extension** — `Prompt.results: Option<Vec<TurnResult>>`;
   `TurnResult {call_id, ok, error, summary}` serde-able, transport-neutral.
2. **`provider/compat/` adapter** — `CompatProvider`/`CompatSession` impls of
   the `Provider`/`Session` SPI over `POST {base}/chat/completions`.
3. **`session.rs` orchestrator** — `SessionLoop` driving
   Computer+Executor+GateRunner+Session+InputEvents end-to-end.
4. **CLI wiring** — `oxkite run --provider openai-compat --model …
   [--base-url …] [--vision] "task"` path in `main.rs` (minimal: enough to
   drive a real session; full UX is WI-3/4).
5. `providers.md` drift fix (Go SDK names → Rust).

Out: Responses-API `computer` tool variant, ACP adapter (WI-8), real
bar/overlay UI (WI-3/4 — review prompts go through a stdin/console
fallback surface for now), voice (WI-12), Devin Cloud (WI-9).

## Contracts

### CompatSession (adapter internals)

- `CompatSession { client: reqwest::Client, cfg, messages: Vec<Message>,
  events_tx, mode: Mode, streaming: bool, seq }`.
- `Mode::{BatchedTools, PerActionTools, JsonPrompt}` — fixed at start by
  `probe()`: a classified retry ladder (WI-0017, see
  `context/decisions/compat-probe-ladder.md`) — required attempt →
  fallback minus `tool_choice` on 4xx → bounded backoff on
  transport/5xx → `ProbeOutcome{mode, reason, pinned}`. Degrades
  suffix the reason on the mode chunk; `extra["tool_mode"]`
  (`auto|toolcalls|jsonprompt`) pins the mode and skips the probe
  (compat-tool-mode-override.md). Result emitted as
  `Event::Chunk(format!("mode: {:?}{}", mode, suffix))` +
  `Status(Listening)`; `mode: probing…` chunks precede retries.
- `prompt(Prompt)`: appends `role:"tool"` msgs for each `results` entry
  (`{tool_call_id: call_id, content: summary-or-error}`), then a `user`
  msg `{text + observation parts}`; issues the completion; translates
  `tool_calls` → `Event::ActionBatch` (batched) or N single-action
  batches (per-action mode); content text → `Event::Chunk`; `Done` action
  in a batch → also emit `Event::Done`.
- `steer(text)`: appends a `user` msg mid-history; `cancel()`: sets
  cancelled flag + aborts in-flight request → `Status(Done)`.
- `take_events`: once-only `mpsc::Receiver` handout, bounded (cap 256);
  `Chunk`s may drop/coalesce on full, `ActionBatch`/`Permission`/`Done`/
  `Error` never (`try_send` fallback = block via send().await in a task).

### Wire types (`provider/compat/wire.rs`)

Serde models — private to the module: `ChatRequest{model, messages,
tools?, tool_choice?, stream, temperature?, max_tokens?}`,
`ChatMessage{role, content, tool_calls?, tool_call_id?}` (content =
untagged `String|Vec<Part>`), `ToolDef`, `ToolCall{id, type,
function{name, arguments}}`, `ChatResponse{choices[.{message,finish_
reason}]}`, `StreamChunk{choices[.{delta{content?,tool_calls?},
finish_reason?}]}`, `ToolDelta{index, id?, function{name?,arguments?}}`.
`base_url` default per provider_id; `extra["api_key_env"]` (default
`OPENAI_API_KEY`) → `Authorization: *** `extra["headers"]` map →
custom headers (LiteLLM virtual-key setups); `extra["vision"]`,
`extra["temperature"]`, `extra["max_tokens"]`, `extra["max_turns"]`,
`extra["max_context_chars"]`.

### Tool surface

- `computer_tool()` → `ToolDef{name:"computer", parameters:
  schema_for!(ComputerArgs)}`, `ComputerArgs{actions: Vec<Action>}`.
- `per_action_tools()` → ~15 `ToolDef`s (one per `Action` variant,
  `parameters` = that variant's args struct via schemars; per-action
  `tool_call` → `ActionBatch{actions:[action]}`).
- JSON-prompt mode: system prompt addendum demands exactly one
  `[{…action…}]` array; parser = first balanced-bracket scan →
  `serde_json::from_value`; failure → corrective user msg once →
  `Event::Error("model produced unparseable action JSON")`.

### SSE (`provider/compat/sse.rs`)

- Line-frame parser over `bytes_stream`: buffer → split `\n\n` →
  `data:` payloads → `[DONE]` or JSON `StreamChunk`. Index-keyed
  `tool_calls` merge (`arguments` string concat). Keepalive/comment
  lines ignored.
- Fallback: first response 4xx/5xx or first frame unparseable → retry
  same request `stream:false`, `streaming=false` sticky.

### History compaction (`provider/compat/history.rs`)

- Strip `image_url` parts from all but the last message each turn.
- `max_turns` (default 40): drop oldest (assistant+tool) round pairs.
- `max_context_chars` (default 200_000, ~4ch/token): exceed → strip
  frames + oldest rounds; still exceed → `Event::Error`.

### SessionLoop (`session.rs`)

```rust
pub struct SessionLoop {
    computer: Box<dyn Computer>, executor: Executor<…>, gate: SafetyGate,
    session: Box<dyn Session>, events: mpsc::Receiver<Event>,
    input_events: mpsc::Receiver<InputEvent>, ui: UiSink, // console impl now
}
pub async fn run(&mut self, task: &str) -> Result<SessionStatus>;
```

Cycle: `observe(ObserveHint{ax:true, frame:vision|diff-needed})` →
`session.prompt(task|results+obs)` → for each `Event`:
- `ActionBatch` → `executor.run_batch` → `GateRunner::process` →
  `executed`→collect `TurnResult`s; `review`→UI prompt (console y/n now)
  → `gate.approve/deny` → resubmit `approved_tail`/`pending_tail`;
  `dropped`→ `Event::Error`-log + continue; `Control{Done}`→ `Status(Done)`;
  `Control{AskUser}`→ console answer → `session.steer(answer)`.
- `Chunk`→UI; `Permission`→same review path; `Status`→UI; `Error`→halt.
- After batch settles → `session.prompt(Prompt{results, observation:
  fresh})` loop continues. `Done`/`Error`/cancel ends.
- `InputEvent::Chord(1)` (Esc×2) → `session.cancel()` + `gate.halt()` +
  drain → `Failed|Done`. `Chord(0)` → pause/resume toggle.
  `Activity` → `gate.set_takeover_active(true)` → pause event dispatch
  until quiet debounce (5s) → resume. `Activity` records feed
  `flag_suspicious` on provider text (`InjectionSignal`→ warning chunk).
- Coordinate validation: targets resolved via `resolve.rs` path;
  out-of-display `Point`s → `Outcome{ok:false}` before substrate call
  (already executor-side; loop asserts via caps check at start).
- `capabilities()` checked at `run()` start: !capture → warn chunk;
  !input_pointer&&!input_keyboard → `Error`.

## Acceptance criteria

1. `cargo check`/`clippy -D warnings`/`fmt`/`deny`/`doc` green; windows
   `oxkite-core` target check green (core stays portable — `TurnResult`
   is serde-only).
2. `Prompt.results` compiles all existing call sites (additive Option).
3. Adapter unit tests (wiremock): batched tool_call → `ActionBatch`;
   multi-tool_call assembly in per-action mode; SSE delta-split
   reassembly; `[DONE]`; SSE→non-stream fallback on 400; tool-result
   message shape echoes `call_id`; auth header from `api_key_env`;
   `extra["headers"]` applied; history compaction strips old frames.
4. JSON-prompt mode: fenced/brace extraction, malformed→retry→Error.
5. Loop integration tests (FakeComputer + scripted `Session` impl or
   wiremock-backed CompatSession): task→observe→batch→gate-review→
   approve→execute→results-back→Done full cycle; Esc×2 → cancel+halt;
   takeover Activity → paused dispatch; denied gate → `dropped`
   surfaced, loop continues; `AskUser` → steer round-trip.
6. `oxkite run …` happy-path compiles; smoke-tested against a wiremock
   fixture or live Ollama if reachable (document which in verify notes).
7. `providers.md` Rust-accurate.
8. All tests hermetic except an explicitly-ignored live test
   (`#[ignore]` + env-gated, e.g. `OXKITE_LIVE_OLLAMA=1`).
