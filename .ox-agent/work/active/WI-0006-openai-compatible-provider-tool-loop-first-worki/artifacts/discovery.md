# Discovery — WI-0006: OpenAI-compatible provider + tool loop (first working agent)

## What ships

Two pieces, matching the WI title and `decisions/provider-spi.md`:

1. **`provider/compat/`** — the first `Provider` implementation: OpenAI-compatible chat-completions tool-loop (`reqwest`, already declared with `json`+`rustls-tls`). Targets Ollama, Ninfer, LiteLLM, vLLM, LM Studio, OpenAI itself — anything serving `POST {base_url}/chat/completions`.
2. **`session.rs` becomes the real orchestrator** — the observe→prompt→events→executor→gate→resubmit→results loop. This is the moment the whole system becomes a working agent: substrate (WI-0002) + executor (WI-0001) + gate (WI-0005) + provider (this WI) connected end-to-end behind a `Session` SPI handle.

## Grounding — what already exists

- **`oxdive_core::provider`** is fully shipped: `Provider::start(SessionCfg) -> Box<dyn Session>`; `Session::{prompt(Prompt), steer(String), cancel, take_events}`; `Event::{Chunk, ActionBatch, Permission{action,reason}, Status, Done{summary}, Error}`. `SessionCfg {provider_id, model, base_url, extra}` — `extra` is the adapter-defined escape hatch for api_key env names, headers, vision/tool-mode flags.
- **`Prompt { text, observation }`** — `observation: Option<Observation>` exists precisely so the loop pushes perception each turn. Confirms the orchestrator-driven shape.
- **`Executor::run_batch(&ActionBatch) -> Vec<ExecRecord>`** — `Executed{index,ok,error,diff}` / `Control{index,action}` (AskUser/Done) / `NeedsReview{index,action}`.
- **`GateRunner::process(records, &gate, app) -> GateOutcome`** — `executed`/`review`(≤1)/`approved_tail`/`pending_tail`/`dropped` (WI-0005). The loop re-dispatches tails iteratively per `gate-ownership.md`.
- **`Action` schema** — serde+schemars; `schemars::schema_for!` can generate the `parameters` JSON Schema for the tool definition directly — no hand-written schema to drift.
- **`FakeComputer`** (`test-support`) — scripted observation queue + act journal + consequences knob. The end-to-end loop test seam.
- **`InputEvents`/`SafetyGate`** — Esc×2→`session.cancel`+`gate.halt`, takeover→`set_takeover_active`+pause.
- **Substrate legs** — `Computer` impl on Linux (X11 full, Wayland partial); `ComputerCaps` for honest-degradation checks before starting a session.

## Transport facts (providers.md, re-verified)

- Baseline wire = `POST /v1/chat/completions`, `messages[]` (system/user/assistant/tool), `tools[]` (`{type:"function", function:{name, description, parameters}}`), response `choices[].message.tool_calls[]` `{id, function:{name, arguments: JSON string}}`.
- Tool results return as `role:"tool"` messages `{tool_call_id, content}` — must echo the call's `id`.
- `stream: true` → SSE `data:` lines ending `data: [DONE]`; chunk deltas may split a `tool_call` across many deltas (index-keyed reassembly). SSE support is the flaky axis across compat servers — Ollama/vLLM/LiteLLM solid; niche ones sometimes 400 on `stream`. Fallback: non-streaming single response.
- Vision: `content` arrays with `image_url: {url: "data:image/png;base64,…"}` — supported on OpenAI, LiteLLM (backend-dependent), Ollama VL models, vLLM VL. NOT universally probeable — needs a config flag + best-effort.
- OpenAI also offers a Responses-API `computer` tool (batched `computer_call`, `environment:"linux"`) — a *variant*, not the baseline; record as follow-up, not this WI.
- Ninfer: strict body validation, chat-completions + Responses — plain compat loop works.
- Rust side: no official openai-rust SDK worth pinning; `reqwest` + serde models of the ~12 request/response types we need is the honest path (the API surface we touch is small and stable). SSE: `eventsource-stream` crate or ~80 lines hand-rolled over `reqwest::bytes_stream` — decide in brainstorm.

## Decision queue for brainstorming

1. **Loop ownership** — orchestrator-driven (`session.rs` drives observe/act; provider = pure conversation+HTTP adapter) vs adapter-internal loop (provider owns Computer handle). ADRs already imply the former: `Prompt.observation`, gate-ownership loop-driven re-dispatch, FakeComputer seam. Likely confirm-and-record, not a real fork.
2. **Results channel** — how executed `Outcome`s re-enter the conversation. `Session` has no `report()`; options: extend `Prompt` with a structured `results` payload (core contract change — ADR amendment territory), or the adapter interprets the next `prompt` as results when flagged via `extra`/marker. Spec must settle this — it's the one contract gap WI-1 left.
3. **Tool surface shape** — one `computer` function with `actions: []` (batched, = ActionBatch 1:1, mirrors SkyDive `computer.commands` + OpenAI's `computer_call`) vs OSWorld-style per-action tools (`left_click`, `type`, … — better small-model reliability). Could ship batched-first with per-action as the probe fallback.
4. **Capability probe** — at `start`: minimal tools[] probe → valid tool_call = tool mode; else degraded coordinate-prompting mode (system prompt demands JSON action array in content, adapter parses). Probe failure modes → `Event::Error` vs degraded.
5. **Streaming on/off** — SSE gives `Chunk` events for transcript UI (SkyDive "talks while it works" parity); fallback non-streaming. Auto-probe or config?
6. **Vision/image attach** — `Observation.frame` → base64 PNG data-URL in the user message. Config flag `vision: true` in `SessionCfg.extra`; default off for non-VL models.
7. **History/compaction** — frames are huge; policy: strip images from all but the last N turns, cap tool-results, token-naïve truncation guard. Spec-level.
8. **Mock-server test seam** — `wiremock` dev-dep vs hand-rolled `TcpListener` fixture: adapter tests must run without Ollama installed.

## Drift notes

- `context/research/providers.md` still names Go SDKs (`acp-go-sdk`, `openai-go`) — transport analysis is accurate, SDK lines are stale. Fix during this WI (Rust: `reqwest`, `agent-client-protocol`, `rmcp`).
- WI-0005's `GateOutcome.dropped`/`pending_tail` semantics are the contract the loop's resubmit path must honor exactly.

## Risks

- Small-model tool-call reliability is the actual product risk (Ollama qwen3-8b vs OpenAI gpt-5.x). Probe + JSON-fallback mode is the mitigation; don't over-promise in copy.
- The orchestrator is the first place all four shipped systems meet — integration bugs cluster here; FakeComputer + mock-HTTP end-to-end tests are the real gate.
- Coordinate-prompting fallback produces brittle parses — keep strict JSON validation + one retry before `Event::Error`.
