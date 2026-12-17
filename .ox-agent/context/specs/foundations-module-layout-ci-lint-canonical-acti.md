---
covers:
  - crates/**
  - .github/**
  - Cargo.toml
  - Cargo.lock
  - deny.toml
  - rustfmt.toml
  - clippy.toml
  - .gitattributes
---

# WI-0001 spec — foundations

Governing ADRs: `context/decisions/{crate-topology,action-protocol,
provider-spi,os-strategy,ci-and-lint}.md`. Analysis trail:
`artifacts/brainstorm-*.md`, `artifacts/discovery.md`.

## Scope — in

1. **`crates/oxkite-core/`** — new lib crate carrying the full contract
   surface (below). Deps limited to: `serde`, `serde_json`, `schemars`,
   `tokio` (sync features), `async-trait`, `thiserror`, `bytes`. No
   OS-specific or UI deps. `#![warn(missing_docs)]`.
2. **`crates/oxkite/` (bin) restructure** — `src/` gains module skeletons:
   `computer/mod.rs`, `provider/mod.rs`, `ui/mod.rs`, `mcp/mod.rs` —
   doc-comment stubs (contents land in their own WIs); existing GPUI
   placeholder moves under `ui/`; `main.rs` becomes wiring only.
3. **CI** — `.github/workflows/ci.yml` per ci-and-lint ADR: ubuntu leg
   (fmt, clippy, test, deny, build) + per-OS compile-check legs where
   resolvable, kache-action cache, sysdep install step incl. `clang`.
4. **Lint/config files** — `deny.toml` (Apache-2.0 license policy,
   advisories, dupes=warn), `.gitattributes` (`*.rs text eol=lf`).
   `rustfmt.toml`/`clippy.toml` only if needed — defaults preferred.
5. **`FakeComputer`** in `oxkite-core` behind `test-support` feature.

## Scope — out (explicit non-goals)

- Real substrate implementations (WI-0002/11/14) — `computer/mod.rs` is
  a stub with cfg-gated `pub mod` declarations and todo docs only.
- Real provider adapters (WI-0006/8/9/13), overlay UI (WI-0003), the
  consequential-review UX + domain policy (WI-0005), MCP server impl
  (WI-0008 — `mcp/` stays a stub), GPUI bar work (WI-0004).
- `Executor` here is the dispatch skeleton only: batch ordering, target
  resolution entry points, overlay routing hook. The review gate lands
  in WI-0005; this WI only surfaces `consequential` and stops there.

## Contracts

### Action schema (`oxkite-core::action`)

```rust
pub struct ActionBatch { pub schema_version: u32, pub actions: Vec<Action> }

#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    Screenshot, CursorPosition, Wait { ms: u64 },
    LeftClick(Target) | RightClick | DoubleClick | MiddleClick — pointer
      variants carry `target: Target` (flattened);
    Move(Target), Drag { from: Target, to: Target, path: Option<Vec<Point>> },
    Scroll { target: Option<Target>, dx: i32, dy: i32 },
    Type { text: String },                       // serde tolerant string|struct
    Key { key: String, modifiers: Vec<Modifier> },// accepts "ctrl+shift+t"
    Annotate { kind: AnnotateKind, target: Target, ttl_ms: Option<u64>,
               text: Option<String> },
    ClearAnnotations, PointerEmphasis { target: Target },
    AskUser { question: String },
    RequestPermission { reason: String },
    Done { summary: String },
    #[serde(other)] Unknown,   // unit — serde's catch-all can't carry a
}                             // payload; adapters needing raw keep it
                              // pre-deserialization

pub enum Target { Ax(AxSelector),          // untagged: Ax tried first —
                  Point { display_id: u32, x: i32, y: i32 } }  // a payload
                  // carrying both selector fields and stray x/y resolves Ax
pub struct AxSelector { pub role: String, pub name: Option<String>,
                        pub path: Option<Vec<String>>,
                        pub bounds_hint: Option<Rect> }
```

`Key` accepts a combo string ("ctrl+shift+t") split on `+`; `"+"` alone is
the literal plus key, a single segment is a literal key, and an empty key
is rejected.

Every action exposes `consequential: bool` (field on pointer/type/key
variants; `request_permission` is always consequential; annotate/observ-
ation are not). `schemars::JsonSchema` on all types; an emitted schema
test asserts the JSON-schema shape matches `oneOf` + required fields.

### Computer (`oxkite-core::computer`)

```rust
#[async_trait] pub trait Computer: Send + Sync {
    async fn observe(&self, hint: ObserveHint) -> Result<Observation>;
    async fn act(&self, batch: &ActionBatch) -> Result<Vec<Outcome>>;
    fn capabilities(&self) -> ComputerCaps;
}
pub struct ObserveHint { pub frame: bool, pub ax: bool }
pub struct Observation { pub frame: Option<Frame>, pub ax: Option<AxTree>,
                         pub displays: Vec<DisplayInfo>,
                         pub warnings: Vec<String> }
pub struct Outcome { pub index: usize, pub ok: bool,
                     pub error: Option<String>, pub diff: Option<FrameDiff>,
                     pub data: Option<OutcomeData> }
pub enum OutcomeData { Image { data_url: String, width: u32, height: u32 },
                       Point { x: i32, y: i32 }, Text(String) }
pub struct ComputerCaps { capture: bool, input_pointer: bool,
    input_keyboard: bool, ax: bool, overlay: bool, global_hotkey: bool }
```

### Provider (`oxkite-core::provider`)

```rust
#[async_trait] pub trait Provider: Send + Sync {
    async fn start(&self, cfg: SessionCfg) -> Result<Box<dyn Session>>;
}
#[async_trait] pub trait Session: Send {
    async fn prompt(&self, prompt: Prompt) -> Result<()>;
    async fn steer(&self, text: String) -> Result<()>;
    async fn cancel(&self) -> Result<()>;
    fn events(&self) -> mpsc::Receiver<Event>;
}
pub enum Event { Chunk(String), ActionBatch(ActionBatch),
    Permission { action: Box<Action>, reason: String },
    Status(SessionStatus), Done { summary: String }, Error(String) }
```

`mpsc::Receiver` (bounded channel, backpressure = bounded size + frame
coalescing policy on the producer side — the compat loop coalesces
`Chunk`s and drops stale `Frame` payloads only, never actions).

### Errors (`oxkite-core::Error`)

```rust
#[derive(Debug, thiserror::Error)]
pub enum Error { Transport(String), Provider(String), Substrate(String),
                 Unsupported(String), Other(#[from] anyhow::Error) }
pub type Result<T> = std::result::Result<T, Error>;
```

One crate-level error type shared by every contract surface — adapters
map their native errors into the matching variant; `Other` keeps the
door open without widening the enum.

### Executor (`oxkite-core::executor`)

```rust
pub struct Executor<C: Computer, O: Overlay> { computer: C, overlay: O }
impl Executor {
    pub async fn run_batch(&self, batch: &ActionBatch) -> Vec<ExecRecord>;
}
pub enum ExecRecord { Executed { index, ok, error },       // ran (or failed)
                      Control { index, action },           // AskUser | Done
                      NeedsReview { index, action, reason } }
pub trait Overlay { /* annotate/clear/pointer_emphasis — stub trait,
                       real impl WI-0003 */ }
```

Dispatch rules: overlay variants route to `O`; `AskUser`/`Done` are
control-plane — they produce `ExecRecord::Control` and never reach the
substrate; all other variants go to `computer.act()`. Contiguous
substrate-bound actions accumulate into one `act` call, flushed before
the next overlay/control op so temporal order matches batch order.
Outcome mapping is **positional**: the i-th `Outcome` answers the i-th
action submitted to that `act` call — missing outcomes produce fail-safe
error records, extra outcomes are dropped (`Outcome.index` is a
substrate-side echo field, not the mapping key). `consequential` actions
split the batch — executor stops at the first consequential action and
returns `ExecRecord::NeedsReview` for it and everything after (the WI-5
gate consumes this signal; no review UX exists yet).

### FakeComputer

`test-support` feature: `FakeComputer::new()` → `queue_observation()`,
`expect_caps()`, `journal() -> Vec<Action>`; scripted `Outcome` queue;
`fail_next(err)` for error-path tests. Deterministic, no OS deps.

## Acceptance criteria (verify checks)

- [ ] `cargo build --workspace` and `cargo test --workspace` clean on
      stable; tests cover: every `Action` variant serde round-trip,
      `"ctrl+shift+t"` string → `Key` parse, `Unknown` catch-all,
      `ActionBatch` envelope round-trip, executor batch ordering +
      NeedsReview stop-at-consequential + overlay routing, FakeComputer
      journal.
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` clean;
      `cargo fmt --check` clean.
- [ ] `cargo deny check` runs (waivers listed in deny.toml are the only
      violations allowed).
- [ ] `cargo tree -p oxkite-core` contains no `gpui`, `xcap`, `enigo`,
      `agent-client-protocol`, `rmcp`, `uiautomation`, `atspi`,
      `wl-cast`, `ashpd`, `cpal`, `rdev`.
- [ ] `cargo doc -p oxkite-core` no missing-docs warnings on public API.
- [ ] `schemars` emission test: `Action`'s JSON-schema is `oneOf` with
      `action` discriminator and required per-variant fields.
- [ ] `.github/workflows/ci.yml` exists with: ubuntu leg running the
      above + `cargo build`; per-OS `cargo check --target` legs (or a
      documented comment where a target can't resolve from Linux);
      `kunobi-ninja/kache-action@v1`; sysdeps install incl. clang.
- [ ] Bin module skeletons exist with doc comments; `main.rs` wires only.
- [ ] `oxkite` bin still compiles+runs (`cargo run` shows the existing
      GPUI placeholder or a stubbed non-GUI head on headless envs —
      choose whichever CI can execute).
- [ ] Zero AI attribution on all committed surfaces (repo rule).
- [ ] `.gitattributes` present (`*.rs text eol=lf`).

## Risk notes for planning

- `aarch64-apple-darwin` check-leg may be SDK-blocked — criterion allows
  a comment-substitute; discover during implementation, don't promise it.
- `test-support` feature on a lib consumed by the bin: the bin's dev-deps
  enable it; feature must never be in `[features] default`.
- GPUI-in-bin compile stays heavy — the module split must not add
  coupling that forces core to rebuild on UI edits (it can't: one-way).
