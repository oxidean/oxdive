# Brainstorm: where the safety gate lives

## Options

**A. `oxdive-core/src/safety/` module** — gate types + policy + state
machine inside the contract crate, alongside `executor.rs`.
- + ADR already assigns "safety-gate types" to core.
- + Fast unit tests (core compiles in seconds, no GPUI/xcap).
- + `NeedsReview`/`Event::Permission`/`Action` are already core types —
  the gate's whole vocabulary is here.
- − Core accumulates policy logic; dependency-free though (serde +
  tokio only).

**B. Bin-side `safety/` module** — gate lives next to `session.rs`.
- + Session loop is the only consumer today; keeps core lean.
- − Gate types referenced by `Event` (already core) — creates a
  core↔bin vocabulary seam: `Event::Permission` carries `Action`, and
  the approval *decision* type would live bin-side while the
  permission event lives core-side. Splitting the protocol across the
  boundary invites drift.
- − Future MCP server (WI-0008) or CLI would need the gate —
  bin-private means re-implementation or later promotion anyway.

**C. Promote `oxdive-safety` crate now** — PLAN.md target shape.
- + Matches aspirational architecture.
- − Promotion rule says "the day a second consumer exists" — none does.
  Session loop is consumer #1; MCP reusing the gate is hypothetical.
- − Ceremony: own manifest, version, dep edges for ~300 lines.

## Recommendation

**A** — `oxdive-core/src/safety/` as a module. The ADR pre-assigned it;
the vocabulary is already core. Promote to `oxdive-safety` when WI-0008
(MCP server) or a second binary consumes it — the module boundary is
shaped for that lift.
