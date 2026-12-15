# WI-0001 discovery — foundations

## Scope (from PLAN.md + title)

Workspace layout, CI, clippy/lint config, canonical action schema, `Computer`
+ `Provider` traits, fake computer for tests. ADRs land here: action
protocol, provider SPI, per-OS strategy.

## Repo state at dispatch

- Cargo workspace `resolver = "3"`, edition 2024, one member `crates/oxdive`
  (bin only — GPUI placeholder in `main.rs`). Full dep set already declared
  and `cargo check`-green on stable 1.100.1 (see tech-stack gotchas).
- No `.github/workflows/` — CI is greenfield. `kunobi-ninja/kache-action@v1`
  is the intended cache; Linux system deps documented in tech-stack.md.
- No lint config (`clippy.toml`/`rustfmt.toml`/`deny.toml` absent).
- Context already indexed: `standards/tech-stack.md` (pinned crates),
  `decisions/language-and-ui.md` (Rust+GPUI ADR), three research digests,
  new `research/action-spaces.md` (written this run).

## Constraints surfaced from research

- **Action schema** must serve four transports at once: OpenAI `tools[]`
  JSON-schema, Anthropic-style member tools, ACP agents via MCP tool
  definitions (rmcp), and GUI-model text parsing. Tagged serde enum is the
  natural fit; details in `context/research/action-spaces.md`.
- **`Computer` trait** mirrors research shape: `observe() -> Frame +
  AXTree`, `act(Action)`; dual-channel (AX-resolved targets preferred,
  pixel fallback) with pre-act coordinate validation (HCU pattern).
  Linux backend lands in WI-0002; WI-0001 needs only the trait + fake impl.
- **`Provider` trait** is session-oriented: `prompt() -> stream of Event`
  (chunks, tool/action requests, permission asks, status). Four
  implementations anticipated (compat loop, ACP, gui-model, Devin REST) —
  the SPI must not assume request/response; steering/cancel are
  first-class.
- **Overlay ops are canonical actions** (`annotate`/`clear_annotations`) —
  executor routes them to the overlay subsystem; providers never see a
  second protocol.
- **Safety gate lives outside the trait** — `consequential: bool` on the
  schema; WI-0005 builds the gate. WI-0001 only carries the flag.
- **Fake computer** is the test seam for executor/provider-loop tests:
  scripted frames + act journal, deterministic, no OS deps.

## Per-OS strategy (for the ADR)

Linux-first (user call): X11 full support (`xcap` XCB, `enigo` XTest,
`atspi`/`xa11y`), Wayland best-effort (`wl-cast` on wlroots, `ashpd`
portal for GNOME/KDE — consent UX, documented gaps). Windows second
(DXGI/SendInput/UIA), macOS third (SCK/CGEvent/xa11y-macos — least-tested,
spike in WI-0014). WSLg is the dev loop; bare-metal validation required
before release.

## CI candidates (decide in specify)

- `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`,
  `cargo check` per OS target (compile-only where deps allow).
- `cargo deny` (licenses/advisories/bans) — reasonable addition.
- Linux runners need the pacman/apt dep set from tech-stack.md + `clang`
  for bindgen (`libspa-sys`); kache-action for cache reuse.
- Compile-gating: `xcap`/`enigo`/`xa11y` are target-gated already;
  windows/macos legs should `cargo check --target` only until their WIs.

## Open questions for brainstorm/specify

1. Crate topology: how many workspace members? Candidates:
   `oxdive-core` (schema+traits), `oxdive-computer` (substrate impls),
   `oxdive-provider` (SPI + adapters), `oxdive` (bin, UI). Fewer crates =
   simpler; more = parallel compile + enforced boundaries (GPUI stays out
   of core).
2. Coordinate space canonicalization (physical px + display id vs
   normalized) — flagged in action-spaces.md.
3. AX target identity: element handles are ephemeral → schema carries a
   re-resolvable selector (role/name/bounds path) not raw handles.
4. Lint bar: clippy pedantic or default+warnings-as-errors; fmt config.
5. `screenshot` as canonical action vs executor-internal observation.

## Specs of record

None exist yet — `context/specs/` holds only the README placeholder. This
item's spec (produced in the specification stage) will be the first;
recommend `ox-agent context promote WI-0001` after specify so later WIs
reconcile against it.

## Findings flags

`entries_written` ✓ (action-spaces.md, project.yaml fix, substrate header)
`bounded_read` ✓ · `findings_summarized` ✓ · `preserves_scope` ✓
