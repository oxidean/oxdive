# WI-0008 implementation plan — ACP provider + MCP server

## S1 — `mcp_serve.rs` skeleton: tool surface + gate wiring (red→green)

- rmcp stdio server, `#[tool]`/`tool_fn` handlers: `computer`,
  `screenshot`, `ax_tree`.
- `computer`: parse `actions` → `ActionBatch` (schemars-derived input
  schema) → `Executor::run_batch` → `GateRunner::process` → outcomes
  text-serialized back. `mcp_review` mode field; `deny` → NeedsReview →
  not-executed outcome row; `elicit` stubbed pending S3.
- `screenshot`: `Monitor::all` + `capture_image` → PNG bytes →
  `Image` content. `ax_tree`: existing AT-SPI leg → bounded digest.
- `NullOverlay` always; overlay ops return delegated-mode error row.
- Server owns `LinuxComputer::detect()` + `Executor` + `SafetyGate`.
- Tests: action-schema parse errors surface cleanly; gate deny mode
  yields the policy row; hermetic on FakeComputer where injectable.
- Gate: `cargo test -p oxdive mcp` green.

## S2 — `provider/acp.rs`: registry + provider + session (red→green)

- Registry table + `acp:<name>` resolution + `--set` escapes; bare
  `acp` errors listing names (test).
- `AcpProvider.start`: `AcpAgentConfig` → `Client.v1().name("oxdive")
  .connect_with(Stdio…)` → `InitializeRequest(V1)` → session with
  `mcpServers` descriptor (command `oxdive mcp-serve`, resolved via
  `std::env::current_exe`'s dir) when `mcp_tools != false`; no fs/
  terminal caps.
- `AcpSession`: `prompt` → `send_prompt(text)`; `steer` →
  prompt-while-running else cancel+re-prompt (pick by wire behavior,
  document); `cancel` → `session/cancel`; `take_events` channel
  fed by the update-mapped reader task.
- Update mapping per ADR — free function `map_update(update) ->
  Option<Event>` for hermetic tests on canned `SessionUpdate` values.
- `session/request_permission` → `Event::Permission` → UI review →
  option-id response.
- Tests: registry, update-mapping (canned updates), Event-shape of a
  scripted stream (no live process — mock the transport if the SDK
  allows, else unit-level).
- Gate: `cargo test -p oxdive acp` green.

## S3 — elicit review + wiring + full gate

- `mcp_review=elicit`: `elicitation/create` through rmcp client channel
  with 60s timeout → deny on expiry; `deny` stays default.
- `main.rs`: `mcp-serve` subcommand; `provider_id` dispatch arm for
  `acp:*`.
- Env-gated smoke (`OXDIVE_ACP_AGENT=/path/to/agent`): spawn →
  initialize → session/new → prompt → first `session/update` chunk —
  `#[ignore]` + docs.
- Gates: fmt, `clippy --workspace --all-targets -D warnings`,
  `cargo test --workspace`, doc, deny, windows `oxdive-core` check.
- Commit: `feat(WI-0008): ACP provider + MCP computer-tools server`.
