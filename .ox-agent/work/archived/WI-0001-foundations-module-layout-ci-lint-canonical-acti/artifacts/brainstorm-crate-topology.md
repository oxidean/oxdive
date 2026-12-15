# Brainstorm: workspace crate topology

The structural decision everything else hangs off. Constraint: GPUI and the
substrate crates must never leak into the core contract surface — core is
what provider adapters, the MCP tool server, tests, and any future remote
executor all depend on.

## Option A — multi-crate now

`oxdive-core` (schema+traits), `oxdive-computer` (substrate impls, cfg-gated),
`oxdive-provider` (SPI + adapters), `oxdive-mcp` (rmcp tool server),
`oxdive-ui` (GPUI), `oxdive` (bin wiring it together).

+ Enforced boundaries; parallel compiles; each WI touches a small crate;
  `oxdive-mcp` is consumable as a lib by foreign agents later.
− Maximum ceremony on day one; six crates where two consumers exist;
  inter-crate refactors (which WILL happen pre-1.0) cost PRs not edits.

## Option B — two crates: `oxdive-core` lib + `oxdive` bin (recommended)

`oxdive-core`: canonical action schema, `Computer`/`Provider` traits, event
types, executor, safety-gate types, `FakeComputer`. Deps: serde, schemars,
tokio, async-trait, thiserror — nothing OS-specific, nothing UI.
`oxdive` (bin): `computer/` substrate impls (cfg-gated), `provider/`
adapters, `ui/` (GPUI), `mcp/` (rmcp server), `main.rs` wiring. Modules are
arranged so a promoted crate boundary is mechanical later (no inward deps).

+ One real boundary where the real seam is (contracts vs implementation);
  core compiles in seconds for fast provider/executor test loops; the
  day WI-8 needs `oxdive-mcp` as a lib for external agents, `mcp/` lifts
  out mechanically because its deps were already only core+rmcp.
− Module discipline is conventional, not compiler-enforced — a reviewer
  must catch `ui/` reaching into `computer/` internals.

## Option C — single bin crate

Everything as modules in `crates/oxdive`.

+ Zero ceremony.
− Every test compile drags GPUI+xcap+rmcp; no way to depend on the schema
  without the whole app; the fake-computer seam wants to live below the
  bin; contradicts the language-and-ui ADR's "keep UI behind a boundary"
  risk mitigation.

## Recommendation

**B**, with the bin's module map pre-shaped for promotion:
`computer/{mod,x11,wayland,windows,macos}.rs`, `provider/{mod,compat,acp,
guimodel,devincloud}.rs`, `ui/`, `mcp/`, `session.rs`, `main.rs`.
Promotion rule (write into the ADR): a module becomes a crate the day a
second consumer exists (WI-8 `mcp/` is the likely first promotion; the
executor may follow when the safety gate ships).

## Disagreement preserved

Multi-crate advocates (A) are right that compile times and enforcement
matter — the rebuttal is that B keeps the promotion cost ~zero *because*
module boundaries are drawn identically. Revisit at WI-8; if `mcp/` lifted
out costs more than a day, B's premise was wrong.
