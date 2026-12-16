# Decision: two-crate workspace — `oxdive-core` lib + `oxdive` bin

Status: accepted 2026-12-15 (WI-0001 brainstorming).
Options analysis: `work/active/WI-0001-*/artifacts/brainstorm-crate-topology.md`.

## Decision

The workspace has two members:

- **`oxdive-core`** — the contract crate: canonical action schema
  (`Action`/`ActionBatch`), `Computer` and `Provider` traits, `Event`
  taxonomy, executor, safety-gate types, `FakeComputer` (behind a
  `test-support` feature). Deps stay minimal: serde, schemars, tokio,
  thiserror/anyhow — no OS-specific, no UI.
- **`oxdive`** (bin) — the application: `computer/` substrate impls
  (cfg-gated per OS), `provider/` adapters, `ui/` (GPUI), `mcp/` (rmcp
  server), `session.rs` orchestration, `main.rs`.

Dependency direction is one-way: bin → core, never reverse.

## Promotion rule

Bin modules are pre-shaped as future crates (`computer/`, `provider/`,
`ui/`, `mcp/` — no inward cross-deps). A module promotes to a workspace
crate the day a second consumer exists; `mcp/` at WI-0008 is the likely
first promotion, executor possibly at WI-0005.

## Rationale

- The real seam is contracts vs implementation. One lib boundary captures
  it: core compiles in seconds (fast provider/executor test loops), is
  consumable without GPUI/xcap, and can be versioned independently.
- Multi-crate-now pays ceremony before consumers exist; single-bin makes
  every test compile drag GPUI+xcap+rmcp and puts the fake-computer seam
  in the wrong place.
- Language-and-UI ADR's risk mitigation ("keep UI behind a boundary") is
  satisfied: GPUI appears only in the bin's `ui/` module.

## Rejected alternatives

- Six-crate split now — ceremony before consumers; re-evaluate per
  promotion rule.
- Single bin crate — loses the contract/impl boundary entirely.

## Risks accepted

- Module discipline inside the bin is conventional, not
  compiler-enforced — code review must catch `ui/` reaching into
  `computer/` internals. If discipline fails twice, promote earlier.
