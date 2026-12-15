# WI-0008 spec — ACP provider + MCP computer-tools server

covers:
  - crates/oxdive/src/provider/acp.rs
  - crates/oxdive/src/mcp_serve.rs
  - crates/oxdive/src/provider/mod.rs
  - crates/oxdive/src/main.rs
  - crates/oxdive/Cargo.toml

## Intent

Two deliverables (ADRs: `acp-registry`, `acp-event-mapping`,
`acp-perception-model`, `acp-review-channel`, `mcp-tool-surface`):

1. **`AcpProvider`** — spawns a registry ACP agent (`devin acp`,
   `hermes acp`, `codex-acp`, `claude-agent-acp`, `gemini --acp`,
   `copilot --acp`, `opencode acp`) or a custom command via
   `--set acp_command=…`, and drives it over ACP **v1** JSON-RPC stdio
   (`agent-client-protocol` 5.9, `process`+`stdio` features).
2. **`oxdive mcp-serve`** — MCP stdio server (rmcp) exposing the
   canonical `computer` tool + `screenshot`/`ax_tree` sidecars; spawned
   by the agent via `session/new`'s `mcpServers`, executing through the
   shared `Executor`+`SafetyGate`+`LinuxComputer`.

## Contracts

1. **Registry** (`provider/acp.rs`): `provider_id "acp:<name>"` →
   `{command, args, env}` per the ADR table. Bare `acp` →
   `Error::Provider` listing known names. `--set acp_command`,
   `--set acp_args` (comma list), `--set acp_env.<K>=<V>` overrides/
   extension.
2. **`AcpProvider.start(cfg)`**: builds `AcpAgentConfig`, spawns via
   `Client.v1().name("oxdive").connect_with(Stdio…)` →
   `InitializeRequest(ProtocolVersion::V1)` → session via
   `build_session_cwd()`/`NewSessionRequest` carrying
   `mcpServers: [oxdive-mcp stdio descriptor]` when
   `extra["mcp_tools"] != false` (default on).
   Client capabilities advertise **no fs, no terminal** — agents
   requiring them fail `session/new` with their own error.
   Spawn/auth failure → `Error::Provider` including the SDK's captured
   stderr tail.
3. **`AcpSession`** implements `Session`:
   - `prompt(Prompt)` → `session.send_prompt(text)`; `observation` and
     `results` **dropped** (documented in code comment — pull model).
   - `steer(text)` → `send_prompt` while a turn is live (ACP allows
     prompt-while-running as interrupt; if the SDK/v1 wire doesn't, the
     fallback is `session/cancel` + re-prompt with the steer text
     prefixed "USER REDIRECT:" — adapter decides, documented).
   - `cancel()` → `session/cancel` notification; `Drop`/shutdown → SDK
     child-guard SIGKILLs the process group.
   - `take_events()` → the Event stream mapped per `acp-event-mapping`.
4. **Update mapping** (verbatim ADR): message chunk → `Chunk`;
   thought chunk → `Chunk` `[thought] `; tool_call lifecycle → `Chunk`;
   plan → `Chunk`; `session/request_permission` → `Event::Permission`-
   style UI review → respond selected option; turn end → `Status`;
   protocol errors → `Error`.
5. **`oxdive mcp-serve`** (subcommand in `main.rs`): rmcp stdio server,
   three tools — `computer{actions:[…]}` (canonical batch, executes via
   `Executor::run_batch` + `GateRunner::process`), `screenshot` (PNG
   Image content), `ax_tree` (bounded digest). Owns its own
   `LinuxComputer` + `Executor` + `SafetyGate` + `NullOverlay`… **or**
   the real overlay when launched under a session — decision: in-process
   `GpuiOverlay` is impossible for a spawned subprocess (separate
   process, no shared channel), so the server uses `NullOverlay` —
   annotate/emphasis actions return `ok:false "overlay unavailable in
   delegated mode"`. Records this limitation.
6. **Review channel**: `--set mcp_review=deny|elicit` (default `deny`).
   `deny` → `NeedsReview` items produce `Outcome{ok:false,"consequential
   action denied by policy (mcp_review=deny)"}`; `elicit` →
   `elicitation/create` through the agent with a bounded timeout
   (60s → deny on expiry).
7. **Process lifecycle**: `mcp-serve` exits on stdin EOF (agent closed
   the transport); the ACP agent's process dies with the `AcpAgent`
   guard; `LinuxComputer` cleanup as in the bin path.

## Out of scope

- Bar-socket review backchannel (deferred per ADR).
- fs/terminal reverse-request handlers (capabilities unadvertised).
- ACP v2 wire (unstable — pin v1).
- Devin Cloud REST (WI-9).
- Non-Linux substrates.

## Acceptance criteria

- [ ] `acp:devin`/`acp:hermes`/etc. resolve through the table; `acp`
        bare errors listing names; `--set acp_command` override works.
- [ ] `Client.v1` handshake + `session/new` sent with `mcpServers`
        descriptor for `oxdive mcp-serve` + no fs/terminal caps.
- [ ] `session/update` kinds map per ADR (unit-tested on canned
        notification values).
- [ ] `session/request_permission` surfaces through `Event::Permission`
        path → selection returned.
- [ ] `prompt` sends text block; `steer` path implemented + documented;
        `cancel` sends `session/cancel`.
- [ ] `oxdive mcp-serve` serves `computer`+`screenshot`+`ax_tree` over
        stdio (rmcp); `computer` executes through `Executor`+gate;
        overlay ops return the delegated-mode error.
- [ ] `mcp_review=deny` fails consequential closed; `elicit` issues
        `elicitation/create` (timeout→deny).
- [ ] Tests: registry table, update-mapping, tool-schema generation,
        gate wiring in mcp-serve (FakeComputer-level where possible).
- [ ] `cargo test --workspace` green; clippy `-D warnings`; fmt; deny;
        doc; windows `oxdive-core` check.
- [ ] Env-gated live smoke (`OXDIVE_ACP_AGENT` points at a real agent
        binary): spawn → session/new → prompt → chunked reply —
        `#[ignore]` + documented.
