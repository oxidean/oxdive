# WI-0008 discovery — ACP provider + MCP computer-tools server

## Intent

Two coupled deliverables (research/providers.md §1):
1. **`AcpProvider`** — a `Provider` impl that spawns a registry ACP agent
   (`devin acp`, `hermes acp`, `codex-acp`, `claude-agent-acp`,
   `gemini --acp`, custom via config) as a subprocess and drives it over
   ACP v1 JSON-RPC stdio via the official `agent-client-protocol` crate.
2. **`oxdive mcp-serve`** — an MCP stdio server (rmcp) exposing the
   canonical action set; passed to the agent via `session/new`'s
   `mcpServers` so the agent *itself* calls click/type/screenshot —
   the delegated-agent path where the agent's own loop acts, and our
   substrate executes.

## What already exists (shipped code)

- `Provider`/`Session`/`Event`/`Prompt`/`TurnResult` contracts
  (`oxdive-core/src/provider.rs`) — the adapter implements exactly these.
- `Executor`+`SafetyGate`+`GateRunner`+`LinuxComputer` (WI-2/5) — the MCP
  server's tool calls dispatch through the *same* executor/gate path, not
  a parallel implementation. `Executor::run_batch`/`run_approved` are the
  dispatch surface.
- `ReviewRequest`+`UiSink::review` — the review surface the MCP server's
  gate needs to reach the user (channel TBD — decision cluster 4).
- `agent-client-protocol` 5.9 + `agent-client-protocol-rmcp` + `rmcp` 3.14
  already declared in `crates/oxdive/Cargo.toml`.
- SDK facts verified from vendored source: `AcpAgentConfig` (command, args,
  env) + `AcpAgent` spawns the subprocess with process-group kill
  semantics (`SIGKILL` group on drop), stderr-tail capture for error
  surfacing; v1 and v2 wires both present — pin **v1** (v2 unstable per
  research). `agent-client-protocol-rmcp` bridges MCP server descriptors
  into `session/new`.

## Mapping notes

- ACP agents own their tool loop — there is **no `Event::ActionBatch`**
  from them. `session/update` notifications map to `Event::Chunk`/
  `Event::Status`; `session/request_permission` (agent→client reverse
  request) maps onto the existing permission/review path.
- `Prompt.observation`/`Prompt.results` have no wire form in ACP —
  screen context reaches the agent through OUR MCP tools (`screenshot`,
  `ax_tree`) that the agent calls on demand; `results` is dropped
  (the agent sees tool outcomes natively). `Prompt.text` →
  `session/prompt` content blocks.
- `fs/*`/`terminal/*` are optional client capabilities — advertise
  neither; agents requiring them fail `session/new` cleanly.
- MCP server process model: `session/new mcpServers` spawns
  `oxdive mcp-serve` per session (stdio); it owns a `LinuxComputer` +
  `Executor` + `SafetyGate` + overlay handle.
- Registry: `provider_id "acp:<name>"` resolves command/args/env from a
  built-in table + `--set acp_command=`/`--set acp_args=` escape hatch.

## Design decisions to queue (brainstorm)

1. **Where consequential review lives in the delegated path.** The MCP
   server's `SafetyGate` needs a review channel with no `UiSink` in
   process: (a) MCP elicitation — server→agent→user prompt round-trip;
   (b) auto-deny consequential (safe default, weak); (c) the MCP server
   connects BACK to the running bar/loop over a local socket for
   `UiSink::review` — real review cards, more plumbing.
2. **Session/update → Event mapping detail** — which ACP update kinds
   become `Chunk` vs `Status` vs dropped (plan/tool_call updates render
   as transcript lines).
3. **Prompt content shape** — text-only vs including a compact
   observation preamble (ax summary) in the first prompt.
4. **Review-channel scope for WI-8** — elicitation-only vs socket
   backchannel (the real SkyDive-parity review UX).
5. **Cancellation mapping** — `session/cancel` vs process kill
   ordering; `Cancel` event → `session/cancel`, drop → SIGKILL group.

## Feasibility verdict

Real but bounded — the SDK does process+wire; the unknowns are
capability negotiation (which registry agents accept `mcpServers`) and
the review channel. Recommend implementing elicitation-or-deny first
(safe), backchannel as a follow-up.
