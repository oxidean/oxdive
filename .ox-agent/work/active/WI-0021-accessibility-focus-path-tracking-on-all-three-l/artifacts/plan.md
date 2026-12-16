# Plan — WI-0021: AX focus-path tracking

Stages are TDD: pure seams get failing tests first, then impl.

## S1 — Linux AT-SPI two-tier focus query (`computer/linux/atspi.rs`)

- Red: unit tests for the pure seams — `role_path_from_chain(Vec<String>)`
  builder (roles root→leaf → Vec<String>), state-set focused/active
  detection over fake state sets, deepest-prefix degrade.
- Impl:
  - `focus_path(&conn, app_proxies)` helper: tier (a) `get_state_set()`
    per depth-1 app (timeout-guarded) → `StateType::Active` carrier;
    tier (b) `CollectionProxy::get_matches*` on the active app for
    `STATE_FOCUSED` → `get_parent` chain → roles.
  - Fallback: no `STATE_ACTIVE` reporter → locate app whose subtree
    contains the focused element via the tier-(b) match's ancestry.
  - `tree()` attaches `focus_path = self.focus_query(...).await
    .unwrap_or(None)` — never errors.
- Green: tests pass; `cargo check` clean.

## S2 — Windows UIA focus (`computer/windows/uia.rs`)

- Red: hermetic test for `parent_chain_roles`-shaped helper over a fake
  chain (pure Vec→Vec); tolerate-None gated test.
- Impl: in `tree_in`, `aut.get_focused_element().ok()` → walk
  `walker.get_parent` collecting `role_of()` → reverse → attach.
- Green + `cargo check --target x86_64-pc-windows-msvc` via xwin.

## S3 — macOS xa11y focus (`computer/macos/ax.rs`)

- Red: pure test for the path builder (app role + subtree parent chain).
- Impl: `provider.focused_app()` → segment; if
  `ElementData.states.focused` populated, scan app subtree → parent
  chain → extend; else stop at app. Errors → `None`.
- Green: `cargo check` cfg(macos) via CI leg; local `cargo test` for
  the pure seams (xa11y types are unix-gated where needed).

## S4 — Contract doc + display-gated tests + sweep

- `computer.rs:78` doc → the encoding/granularity contract.
- Gated tests per spec AC4 (linux shape-tolerance under
  `OXDIVE_TEST_DISPLAY`; windows tolerant-None leg; macos degrade).
- Full sweep: fmt, clippy `-D warnings`, workspace tests, deny, doc,
  windows-msvc core check.
- Live WSLg degrade evidence: observe shows `focus_path` absent/None
  without crashing.

## Verification

`oxdive doctor`/observe smoke on WSLg (degrade evidence) + CI legs for
windows-native/macos compile+test. ACs map to spec 1–7.
