# Option analysis — the MCP computer-tools surface

## What the server exposes

Two surface options:

### A. One `computer` tool, canonical batch args — RECOMMENDED

`computer { actions: [...] }` taking the canonical `ActionBatch` schema
verbatim (schemars-derived JSON schema is already the tool surface for
the compat provider — same source of truth). Screenshot/ax are `Action`s
or two tiny sidecar tools (`screenshot`, `ax_tree`) since ACP agents
also need pull-perception that isn't an action.

- Pros: one schema, already tested, guide-mode conversion + gate apply
  uniformly inside `Executor`.
- Cons: none real — the batch shape is what the model emits anyway.

### B. Per-action tools (click, type, scroll...)

17 tool defs mirroring variants.

- Cons: duplicate schema maintenance; ACP agents handle single-action
  calls fine but the batch is our speculative-execution unit — keep it.

## Perception sidecars

`screenshot` → PNG (mcp `Image` content) — image-bearing tool;
`ax_tree` → compact JSON/text digest with budget. Both pull-on-demand.

## Safety wiring inside the server

Tool handler → `Executor::run_batch` → `GateRunner::process` → review
per review-channel ADR (auto-deny/elicit). Consequential grant cache
lives in the server's `SafetyGate` for the session's lifetime.
