# Decision: MCP surface = one `computer` tool (canonical batch) + perception sidecars

Status: accepted 2026-12-15 (WI-0008 brainstorming).
Analysis: `work/active/WI-0008-*/artifacts/brainstorm-mcp-tool-surface.md`.

## Decision

`oxdive mcp-serve` exposes:

- **`computer { actions: […] }`** — takes the canonical `ActionBatch`
  schema verbatim; schemars derives the MCP tool's input schema from the
  same source of truth as the compat provider's `tools[]`. Execution
  runs `Executor::run_batch` → `GateRunner::process` → review per
  `acp-review-channel.md`. Returns the per-action outcomes as the tool
  result.
- **`screenshot`** — returns a PNG (`Image` content block) of the
  primary display.
- **`ax_tree`** — returns a bounded text digest of the accessibility
  tree (depth/app-budgeted).

Perception is pull-model per `acp-perception-model.md`.

## Rationale

The batch IS the speculative-execution unit and the schema is already
derived + tested; guide-mode conversion and the gate apply uniformly
inside `Executor` — no parallel action path.

## Rejected

- Per-action tools: duplicate schema maintenance; loses batch
  semantics.

## Risks

- Agents that emit malformed `actions` get a schema error — bounded
  retry handled agent-side; our error text names the offending field.
