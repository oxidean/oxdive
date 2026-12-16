# Brainstorm — Windows Ax leg: `uiautomation` vs `xa11y-windows`

## Option A: raw `uiautomation` 0.26 (recommended)

Direct UIA via the crate already declared in `cfg(windows)` deps.
`UIAutomation::new()` → `get_root_element` / `element_from_point` /
`filter_tree_walker` / `*_build_cache` batching.

- Pros: zero new deps; full control over `AxSelector` semantics (role/name
  matching, app-level pruning, timeouts); `*_build_cache` batching avoids
  the IPC-slow naive walk the substrate research warns about; UIA is the
  canonical Windows AX (covers Win32/WPF/UWP/Electron/Qt).
- Cons: COM-bound (calls must stay on the leg's dedicated thread or be
  marked MTA-safe); verbosity — more code than a locator API; per-call
  timeout strategy is ours to implement (UIA has no query timeout — a hung
  provider hangs the call → must run the walk on a worker thread with a
  recv timeout, same trick as AT-SPI's).

## Option B: `xa11y-windows` 0.16.4

The locator-style AX client purpose-built for computer-use agents;
`xa11y` is already in the manifest for macOS later.

- Pros: API designed around `locator(role).name(...)` → maps cleanly onto
  `AxSelector`; rayon-backed traversal; shares the xa11y mental model with
  the future macOS leg.
- Cons: +1 dependency for semantics we already encode in `AxSelector`;
  thinner escape hatches if its timeouts/blacklist differ from our needs;
  version churn risk (0.16).

## Risks / open questions

- UIA hanging providers (some apps wedge queries) → whichever impl, the
  tree walk runs on a worker thread with a timeout + per-process blacklist
  — same policy as AT-SPI leg.
- COM apartment: UIA calls need an initialized apartment; keep them inside
  the leg impl and never on the tokio executor threads.
- Element lifetime: UIA elements are COM proxies — extract
  bounds/name/role eagerly at resolve-time, don't retain proxies across
  turns (they stale fast).

## Recommendation

Option A (`uiautomation`), worker-thread walk + timeout + blacklist. Keep
`xa11y` un-adopted until WI-0014 where it's the only viable path.
