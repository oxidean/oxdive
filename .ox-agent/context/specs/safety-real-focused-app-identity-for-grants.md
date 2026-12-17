# WI-0023 spec — real focused-app identity for grants

## Intent
Replace the hardcoded `"desktop"` grant key with the real focused-app
identity so session grants are actually app-scoped.

## Contract

### `Computer::focused_app()` (oxkite-core/computer.rs)
```rust
/// Best-effort focused-application identity for safety-grant keying
/// (`focused-app-*` ADRs). Lowercased platform app name; `None` when
/// undeterminable. Default impl returns `None` — legs override.
async fn focused_app(&self) -> Option<String> {
    None
}
```

### Per-leg sources
- **AT-SPI**: inside the existing two-tier focus query — the app
  whose subtree contains the `State::Focused` element yields its
  accessible `name` (the same `get_state`/CollectionProxy query
  `focus_path` runs; return the app name alongside or via a parallel
  entry point sharing the bounded-query discipline).
- **UIA**: `GetFocusedElement` → `CurrentProcessId` → process image
  name, lowercased (worker thread, like focus_path).
- **macOS**: `focused_app()` element `name`, lowercased.
- **Others** (Wayland portal etc.): default `None`.

### Session loop (session.rs)
- `let app = "desktop"` → `self.executor.computer().focused_app().await`.
- `GateRunner::process(records, &gate, app.as_deref().unwrap_or("*"))`.
- On approve with `Some(app)`: `gate.approve(&action, app)` (existing
  semantics — durable session grant).
- On approve with `None`: **no `approve` call** — `run_approved`
  executes the reviewed action once; the next consequential action
  re-prompts (`focused-app-degrade` ADR).
- `on_permission` (:645) uses the same identity + same approve
  semantics.

### Review UX
`ui.review` currently gets a `ReviewRequest` — identity display is a
warning-string concern, not a contract change: the loop may prepend
"in {app}" / "in unknown application" to its existing warn before
review (cheap, honest; no UiSink change).

## Non-goals
- Cross-platform identity equality, persisted grants, PID-keyed
  grants, structured ids — all rejected in brainstorm.
- focus_path integration (identity piggybacks its query internally
  on AT-SPI but is a separate return).

## Acceptance criteria
1. [VERIFIED] `focused_app` exists on `Computer` with `None` default; Linux leg
   implements it via the AT-SPI focus query.
2. [VERIFIED] `GateRunner::process`/`approve`/`on_permission` no longer see the
   literal `"desktop"` — grep-verifiable.
3. [VERIFIED] Approve-with-identity records a durable grant (existing
   `safety_gate` tests still green; new test: grant keyed on
   "firefox" doesn't match decide_for "terminal").
4. [VERIFIED] Approve-without-identity executes once, records no grant —
   a pure gate/runner test at the session-semantics level
   (`decide_for(action, "*")` + no approve ⇒ next decide is
   NeedsUser).
5. [VERIFIED] UIA impl compiles under `cargo xwin check`; macOS syntax-verified.
6. [VERIFIED] Full gates: `cargo test`, clippy `-D warnings`, fmt, deny.
7. [VERIFIED] Live WSLg session completes; identity degrades to `None`→`*`
   harmlessly (no focused app on that bus).

## Files
- `crates/oxkite-core/src/computer.rs` — trait method + doc.
- `crates/oxkite/src/computer/linux/atspi.rs` — impl.
- `crates/oxkite/src/computer/linux/mod.rs` — LinuxComputer wiring.
- `crates/oxkite/src/computer/windows/uia.rs`, `windows/mod.rs` —
  impl + wiring.
- `crates/oxkite/src/computer/macos/ax.rs`, `macos/mod.rs` —
  impl + wiring.
- `crates/oxkite/src/session.rs` — identity sourcing + approve
  semantics.
- `crates/oxkite-core/src/safety/mod.rs` or tests — approve-once
  semantics test (gate-level, no session needed).
