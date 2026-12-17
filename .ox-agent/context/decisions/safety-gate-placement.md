# Decision: safety gate lives in `oxkite-core::safety`

Status: accepted 2026-12-15 (WI-0005 brainstorming).
Options analysis: `work/active/WI-0005-*/artifacts/brainstorm-gate-placement.md`.

## Decision

The safety gate — `SafetyGate` state machine, `Grant`/`Verdict`/
`ReviewRequest` types, injection hook — is a module of `oxkite-core`
(`src/safety/`), not a separate crate and not bin-side.

## Rationale

- `crate-topology.md` already assigned "safety-gate types" to core;
  this is that assignment exercised, not a new decision.
- The gate's entire vocabulary (`Action`, `ExecRecord::NeedsReview`,
  `Event::Permission`) is core-owned — a bin-side gate would split the
  protocol across the crate boundary.
- Core compiles in seconds without GPUI/xcap — gate tests stay in the
  fast loop.
- Promotion rule preserved: the module is shaped as a future
  `oxkite-safety` crate (no inward deps); promotion triggers on a
  second consumer (WI-0008 MCP server is the candidate).

## Rejected alternatives

- Bin-side `safety/` module — splits the review protocol across the
  core/bin seam; WI-0008 would re-implement.
- `oxkite-safety` crate now — ceremony (~300 lines, one consumer)
  before the promotion rule's trigger.

## Risks accepted

- Core grows policy logic; mitigated by keeping it dependency-free
  (serde + tokio only) and module-bounded.
