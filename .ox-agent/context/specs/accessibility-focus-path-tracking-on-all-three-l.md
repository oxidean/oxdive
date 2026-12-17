# Spec — WI-0021: AX focus-path tracking on all three legs

Intent: populate `AxTree.focus_path` on every real leg so observations
tell the model *which app/window/element holds keyboard focus*.
Governing ADRs: `focus-path-encoding`, `atspi-focus-strategy`,
`focus-path-granularity`, `macos-focus-depth`, `focus-query-composition`.

## Contracts

1. **Encoding** — `focus_path` entries are lowercased role names,
   root→focused, identical in meaning to `AxSelector.path` (ancestor-
   role subsequence, `resolve.rs::path_satisfies`). A populated path
   MUST be usable as `AxSelector.path` input. No schema/wire change:
   `ax_text()` already serializes the field (`"focus_path": null`
   today → populated after).

2. **Granularity** — deepest determinable prefix: full element path
   ideal; app-only `["application"]` (plus deeper partial) when the
   element tier is undeterminable; `None` only when *nothing* is
   determinable (no focused app, headless, query error). Query failure
   MUST degrade to `None`/prefix — never fail `tree()` (WI-0018
   contract; the failure may append an `Observation.warnings` entry
   where the leg surfaces warnings, else stay silent-per-field).

3. **Composition** — each leg's `tree()` runs its normal walk, then
   performs the platform focus query and attaches the result
   (`focus_path = query().await.ok()` shape). No `Ax` trait change.

4. **Linux AT-SPI** (`atspi.rs`) — two-tier bounded query:
   (a) `get_state_set()` on each depth-1 app proxy → app carrying
   `StateType::Active` (or the app whose subtree contains the focused
   element when no app reports active) supplies the first segment;
   (b) `CollectionProxy::get_matches*` scoped to that app with a
   `STATE_FOCUSED` match-rule → `get_parent` chain up to the app root
   for remaining segments. Total IPC ≈ n_apps + 2. Honor `IPC_TIMEOUT`
   per call; a blacklisted app is skipped in tier (a).

5. **Windows UIA** (`uia.rs`) — `UIAutomation::get_focused_element()`
   → `walker.get_parent` chain to root collecting `role_of()` per
   ancestor → reverse → path (first segment = the owning app's role,
   matching the tree's depth-1 app nodes).

6. **macOS xa11y** (`ax.rs`) — `provider.focused_app()` → app segment;
   if `ElementData.states.focused` is populated, scan that app's
   subtree for the focused element and parent-chain intermediates;
   else path stops at app. Provider error → `None`.

7. **Doc** — `computer.rs` field doc gains the encoding+granularity
   contract (roles, deepest-determinable, `None` semantics) so future
   legs implement the same convention.

## Non-goals

- Live focus-*change* events/subscriptions (separate concern).
- New actions or selector grammar.
- WI-0023's grant wiring — this WI lands the datum it consumes.
- Element-value reads (WI-0022).

## Acceptance criteria

1. [VERIFIED] Hermetic unit tests for the pure seams on every implementable
   platform: parent-chain→roles path building (UIA + macOS shapes),
   `STATE_ACTIVE`/focused detection over a fake state-set (AT-SPI),
   deepest-prefix degrade (app-only when element tier errors).
2. [VERIFIED] `focus_path` entries match `path_satisfies` input form — a test
   feeds a constructed path through the selector matcher.
3. [VERIFIED] Failure injection: focus query error ⇒ `tree()` still returns with
   `focus_path: None` (or a prefix), no error propagation.
4. [VERIFIED] Display-gated legs where CI supports them: linux gated test asserts
   shape-tolerance (never errors); Windows `get_focused_element` leg
   asserts path structure when the runner yields a focused element,
   tolerating `None` (runner focus is unreliable); macOS asserts
   degrade-only (TCC).
5. [VERIFIED] No regression: `tree()` return shape, node contents, and timing
   bounds unchanged apart from the new field.
6. [VERIFIED] `cargo test` green on all suites; fmt/clippy/deny/doc clean;
   `cargo check -p oxkite --target x86_64-pc-windows-msvc` clean;
   `cargo check` cfg(macos) validated via CI leg.
7. [VERIFIED] Live evidence (local): `oxkite` observe on this WSL host shows
   `focus_path` degrading honestly (no a11y bus → `None` + warning or
   silent field, per contract 2) — not a crash.
