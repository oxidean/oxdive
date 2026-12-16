# WI-0021 discovery — AX focus-path tracking on all three legs

## The gap

`AxTree.focus_path: Option<Vec<String>>` (`crates/oxdive-core/src/computer.rs:79`) is
a declared contract field — "Selector path to the focused node, when determinable" —
populated by **no** real leg:

| Site | Leg | Today |
|---|---|---|
| `computer/linux/atspi.rs:71` | AT-SPI | `focus_path: None` + "later refinement" |
| `computer/windows/uia.rs:230` | UIA | `focus_path: None` |
| `computer/macos/ax.rs:142` | xa11y | `focus_path: None` + parity comment |

`linux/mod.rs:399` and `computer/mod.rs:385` are test stubs — not real sites.

## Wire path — free

`compat/mod.rs:645` `ax_text()` serializes the whole `AxTree` via
`serde_json::to_string`. `focus_path` has no skip attr, so it serializes today as
`"focus_path": null` inside the `[accessibility-tree]` part — populating it reaches
the model (and every serde consumer) with **zero wire/schema changes**. No other
consumer exists yet.

## Path encoding — the contract ambiguity to pin in spec

`Vec<String>` — what are the entries? The only in-repo convention is
`AxSelector.path: Option<Vec<String>>` (action.rs:66): an **ancestor-role
subsequence** (lowercased roles, root→target; `resolve.rs::path_satisfies`,
`uia.rs::path_satisfies` identical semantics). Decision space:

- **A. Roles only** — `["application","frame","edit"]`. Consistent with
  `AxSelector.path`; a populated path can feed straight back into a selector.
  Cheap to build (roles already collected during walks).
- **B. role+name** — `["application Terminal","frame shell","edit"]`. More
  informative to a human/model reading the tree, breaks selector reuse.
- **C. App-level only** — first segment only (`["application"]` + app name as a
  second convention field?). Cheapest; misses element focus.

Direction: **A** (roles) for structural consistency, with the focused *app name*
surfaced through the app node's own `name` (already populated) — the model reads
`root.children[i]` to name the focused app.

## Per-platform query surface

### Linux AT-SPI (atspi 0.30, `proxies` feature)

- `AccessibleProxy::get_state_set()` → `StateSet` — `StateType::Focused`
  (element), `StateType::Active` (toplevel window of the focused app).
- **Cost is the design problem**: per-node `get_state_set` adds one IPC round
  trip × ~hundreds of nodes — would blow the walk's `IPC_TIMEOUT` budget.
- Cheaper options:
  - `CollectionProxy::get_matches*` with a state match-rule — one IPC call
    returns all matches for `STATE_FOCUSED` under a root; then derive the path
    by parent-walking (`get_parent` chain) or by matching against the walked
    tree position.
  - Two-tier: app-level via `STATE_ACTIVE` scan at depth-1 (one call per app —
    bounded), element-level via collection match inside the active app only.
- No session bus (WSLg, headless) → `connection()` already errors → the existing
  WI-0018 warnings path carries the degrade.

### Windows UIA (uiautomation 0.26)

- `UIAutomation::get_focused_element()` → `UIElement` — direct, one call.
- `walker.get_parent(el)` chain → collect `role_of()` per ancestor → reverse →
  path. Trivial; no tree-walk cost. `tree_in()` already holds `aut`.

### macOS xa11y (0.16.4)

- Provider trait: `focused_app() -> Result<ElementData>` — app-level focus, free.
- `ElementData.states.focused` exists per element (`xa11y-core/app.rs:878` /
  `cli.rs:1640`) — element-level focus possible **if** states are populated by
  `find_elements`/`get_children` (verify at impl; else `AXFocusedUIElement` attr
  via xa11y-macos' internal ax helpers — `ax.rs:884` shows the pattern).
- Honest degrade: app-level-only path (`focused_app()` role+position) when
  element states aren't populated.

## Interactions

- **WI-0023 (grant app identity)**: `focus_path`'s first segment is exactly the
  "focused app" the safety `Grant{app}` wants. Land this first so WI-0023 can
  consume `tree().focus_path` / the focused-app segment rather than growing a
  second query channel.
- **WI-0022 (AtspiValue)**: same `walk()` in atspi.rs — stage ordering avoids
  churn (0022 runs after).
- **Degrade contract (WI-0018)**: focus query failure must not fail `tree()` —
  `focus_path: None` on query error, matching "when determinable".

## Verification reality

- Linux CI: `dbus-run-session` + xvfb exists (`.github/workflows/ci.yml`) but
  at-spi2-registryd may be absent → display-gated test can assert *shape*
  (focus_path present-or-None, never errors), not a real focused app — unless
  the job installs at-spi2 + a test app.
- Windows CI (`windows-latest`): `get_focused_element` works on hosted runners
  (real desktop session) — a native test could assert non-None structure; keep
  it tolerate-None since runner focus state is unreliable.
- macOS CI: TCC-ungranted → `focused_app()` errors → assert degrade only.
- Hermetic: pure path-building helpers (parent-chain → roles; state-set →
  focused flag) are unit-testable everywhere.

## Size

Small-medium: one shared contract clarification + three leg implementations,
heaviest on AT-SPI (cost-aware query design). No provider wire changes, no new
deps (all APIs already in-tree).
