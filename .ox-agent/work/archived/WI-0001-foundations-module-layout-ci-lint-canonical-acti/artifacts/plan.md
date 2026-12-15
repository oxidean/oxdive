# WI-0001 implementation plan

Spec: `artifacts/spec.md`. ADRs: `context/decisions/*`.
Six stages, each independently testable, ordered by dependency.

## Stage 1 — `oxdive-core` crate skeleton

Create `crates/oxdive-core/` (lib): Cargo.toml (deps: serde, serde_json,
schemars, tokio/sync, async-trait, thiserror, bytes; feature
`test-support` non-default), `src/lib.rs` (`#![warn(missing_docs)]`,
module decls: `action, computer, provider, executor, overlay, fake`),
workspace `members` += `crates/oxdive-core`, bin gets `oxdive-core`
path dep.
Gate: `cargo build -p oxdive-core` clean.
Depends on: nothing.

## Stage 2 — action schema + serde tests

`action.rs`: `ActionBatch`, `Action` (all spec variants), `Target`,
`AxSelector`, `Point`, `Rect`, `Modifier`, `AnnotateKind`, `consequential()`
accessor, `DisplayInfo`, `Frame`/`FrameDiff`/`AxTree` minimal types.
Tolerant serde: `key` accepts `"ctrl+shift+t"`; `#[serde(other)]` →
`Unknown{raw}`. `schemars::JsonSchema` everywhere.
Tests: round-trip every variant; string-key parse; Unknown catch-all;
batch envelope; `action`-discriminated `oneOf` in emitted schema.
Gate: `cargo test -p oxdive-core action` green.
Depends on: S1.

## Stage 3 — traits + event taxonomy

`computer.rs` (trait + Observation/Outcome/Caps/ObserveHint/DisplayInfo),
`provider.rs` (Provider/Session traits, Event enum, Prompt, SessionCfg,
SessionStatus), `overlay.rs` (stub `Overlay` trait: annotate/clear/
pointer_emphasis returning `Ok(())`-shaped contract).
Gate: `cargo doc -p oxdive-core` clean re missing_docs; `cargo build`.
Depends on: S2 (Event carries ActionBatch; Observation carries schema types).

## Stage 4 — executor + FakeComputer + tests

`executor.rs`: `Executor<C: Computer, O: Overlay>`, `run_batch` dispatch
(overlay→O, else→computer.act; first `consequential` → NeedsReview for
remainder). `fake.rs` (`test-support`): FakeComputer scripted observe/act
journal, `fail_next`, FakeOverlay recording calls.
Tests: batch ordering, NeedsReview split correctness (consequential index
+ tail), overlay routing, fake journal fidelity, error-path Outcome.
Gate: `cargo test -p oxdive-core executor fake` green.
Depends on: S2, S3.

## Stage 5 — bin restructure

`crates/oxdive/src/`: `computer/mod.rs`, `provider/mod.rs`, `ui/mod.rs`,
`mcp/mod.rs` stubs (doc comments + cfg-gated `pub mod` decls per
os-strategy ADR); existing GPUI code moves `main.rs` → `ui/mod.rs` (or
`ui/app.rs`); `main.rs` = wiring only; `session.rs` placeholder.
Gate: `cargo build` + `cargo run --bin oxdive` (or `cargo check` where
headless GPUI can't init — decide by env).
Depends on: S1 only (bin doesn't yet consume core types deeply — keeps
S5 parallel-safe but done last for tidiness).

## Stage 6 — CI + lint config

`.github/workflows/ci.yml` per ci-and-lint ADR (ubuntu leg: sysdeps+clang,
kache-action, fmt/clippy/test/deny/build; per-OS `cargo check --target`
legs best-effort w/ fallback comment); `deny.toml` (apache-2.0 allow,
advisories deny, dupes warn); `.gitattributes` (`*.rs text eol=lf`);
`#![warn(missing_docs)]` verified on; README badge optional.
Gate: local `cargo deny check` + `cargo clippy --all-targets -D warnings`
+ `fmt --check` all green; workflow validated by the PR push itself.
Depends on: S1–S5 (tests/bin must exist for CI to mean anything).

## Risks / assumptions

- `cargo check --target aarch64-apple-darwin` may be SDK-blocked →
  degrade to comment per ADR (acceptable, spec allows).
- `deny.toml` will flag GPUI duplicate deps → `multiple-versions = "warn"`.
- Stage order S2→S4 is strict (types→traits→executor); S5/S6 could
  parallel but run sequentially — one implementer.
- kache-action caching: first CI run is cold (~minutes, GPUI graph) —
  acceptable.
