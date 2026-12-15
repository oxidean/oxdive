# Research: provider abstraction for heterogeneous agent backends

Target providers: **OpenAI** (Responses/chat-completions + computer tool), **Devin** (cloud REST + `devin acp` local), **Hermes** (`hermes acp`), **OpenAI-compatible** services (Ollama, Ninfer, LiteLLM, vLLM, LM Studio, NVIDIA NIM), and OSS GUI models (UI-TARS-2, OpenCUA, ShowUI, SeeClick).

## Interface shape

```go
type Provider interface {
    StartSession(ctx, SessionSpec) (Session, error)
}
type Session interface {
    Prompt(ctx, []ContentBlock) error      // steering = just another prompt mid-run
    Events() <-chan Event                  // chunks, tool/action requests, permission asks, status
    RespondPermission(id string, allow bool) error
    Cancel(ctx) error
    Close() error
}
```

## Transports (4 cover everything)

### 1. ACP transport — the big win (Devin local, Hermes, Codex, Claude Code, Gemini, Copilot, OpenCode…)

Agent Client Protocol: JSON-RPC 2.0 over stdio, agent spawned as subprocess. Client surface: `initialize`, `authenticate`, `session/new` (accepts `mcpServers`!), `session/prompt`, `session/cancel`, `session/set_mode`. Agent→client: `session/update` streams (chunks, tool calls, plan), `session/request_permission`, `fs/*`, `terminal/*` reverse requests.

- **Registry:** `zed: acp registry` — Devin, Hermes (`hermes acp`), `codex-acp`, `claude-agent-acp`, `gemini --acp`, `copilot --acp`, OpenCode, Goose, more. One adapter = the whole registry.
- **Go SDKs:** `caelis-labs/acp-go-sdk` (v1 wire, `stdio.StartClient` spawns the subprocess — best fit); `coder/acp-go-sdk` (most mature, more plumbing); `mukulmantosh/acp-go` (minimal). Pin to **v1 wire** — v2 unstable.
- **`devin acp`:** local process, cloud brain — auth via `WINDSURF_API_KEY`/`devin auth login`, flags `--agent-type`, `--model`.
- **`hermes acp`:** NousResearch/hermes-agent `acp_adapter/`; honors `mcpServers` from `session/new`.
- **Key move:** ship OxDive's computer tools as an **MCP server** → pass via `mcpServers` in `session/new` → any ACP agent gains click/type/screenshot without custom glue. This is the delegated-agent path.

### 2. OpenAI-compatible tool-loop (the "local driver" loop — SkyDive's actual shape)

Built-in agent loop: observe (screenshot + AX) → chat completions with `tools[]` (our canonical computer actions) → execute → feed results. Works against **every** `/v1/chat/completions` service: Ollama, LiteLLM, vLLM, LM Studio, NIM, **Ninfer** (real: Neroued/ninfer, C++/CUDA Qwen3/GLM engine, exposes chat-completions + Responses + Anthropic surfaces), and OpenAI itself.

- Tool-call quality varies per model → capability probe at session start; fall back to screenshot+coordinate-prompt mode for non-tool models.
- **Variants:** (a) chat-completions tools loop (baseline); (b) OpenAI Responses API `computer` tool (`{type:"computer", environment:"windows|mac|linux"}` → `computer_call` items with batched `actions[]` — we execute, return screenshots); (c) Anthropic `computer_toolset_20260801` (17 member tools, `tool_use`/`tool_result` blocks).
- Go SDKs: `openai/openai-go` (official), `sashabaranov/go-openai` (community).

### 3. GUI-model adapter (local speed path)

UI-TARS-2/-1.5 (vLLM-servable, Apache-2.0), OpenCUA (OSWorld-Verified SOTA but custom M-RoPE → needs their vLLM fork), ShowUI-2B, SeeClick output **native action formats** (pyautogui-ish code or structured action tuples), not `tool_calls`. Adapter parses their action space → canonical actions. VLM screenshot prompting → this is the closest we get to SkyDive's latency locally.

### 4. Devin Cloud REST (true delegation)

`POST /v3/organizations/{org}/sessions` {prompt, repos, max_acu_limit, structured_output_schema} → poll `GET …/sessions/{id}/messages` (no streaming; backoff poll → synthesize Events). `POST …/messages` steers (auto-resumes suspended). Auth: `Bearer cog_…`. For "take over my desktop" use, Devin Cloud drives its own machine — the useful OxDive mode is task delegation + status surfacing in the bar.

## Canonical action protocol (our `computer.commands`)

One internal schema every adapter emits — modeled on OSWorld/Anthropic action space:

`screenshot, left_click, right_click, double_click, middle_click, move, drag, type, key (modifiers+combo), scroll, wait, cursor_position` **plus SkyDive-style overlay ops:** `annotate {pointer|circle|draw|text, target, ttl}`, `clear_annotations`, `pointer_emphasis` **plus:** `ask_user` (clarify), `request_permission` (consequential actions), `done {summary}`.

Executors validate coordinates against AX bounds before acting (HCU pattern); actions carry `consequential: bool` → safety gate.

## Per-provider matrix

| Provider | Transport | Perception → provider | Action | Notes |
|---|---|---|---|---|
| OpenAI (chat/resp) | compat loop | screenshots ± AX text | `tools[]` / `computer` tool | `computer` tool GA env="windows|mac|linux" |
| Anthropic | compat variant | same | `computer_toolset` member tools | 17-tool action space ~ canonical set |
| Ollama/vLLM/LM Studio/NIM/LiteLLM | compat loop | same | `tools[]` or coordinate prompting | capability probe |
| Ninfer | compat loop | same | `tools[]` (chat + responses) | strict body validation — no legacy endpoints |
| UI-TARS-2 / OpenCUA / ShowUI | gui-model | screenshot only typically | native action format parse | local GPU = SkyDive-ish latency path |
| Devin (`devin acp`) | ACP | screen context as prompt/MCP | our MCP tools | local proc, cloud brain |
| Hermes (`hermes acp`) | ACP | same | our MCP tools | curated acp toolset; honors mcpServers |
| Codex/Claude/Gemini/Copilot CLIs | ACP | same | our MCP tools | registry-standard |
| Devin Cloud | REST poll | prompt text | n/a (delegated) | task offload + status UI |

## Unknowns / caveats

- `devin acp` local-vs-cloud execution boundary not fully documented; still billed/account-bound.
- Devin Cloud = poll-only, no streaming/webhooks.
- ACP v2 unstable → pin v1 SDK.
- OpenAI `computer` tool access historically tier-gated; verify org model access.
- OpenCUA needs custom tokenizer/RoPE — not stock vLLM.
