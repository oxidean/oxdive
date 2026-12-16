# Decision: raw `uiautomation` crate for the Windows Ax leg

Status: accepted 2026-12-15 (WI-0011 brainstorming).

## Decision

Implement the Windows `Ax` leg directly on `uiautomation` 0.26
(already a `cfg(windows)` dependency): `UIAutomation::new()`,
`get_root_element` / `element_from_point`, `filter_tree_walker`, and
`*_build_cache` batching. The tree walk runs on a dedicated worker
thread with a receive timeout and a per-process blacklist — the same
hung-provider policy as the AT-SPI leg.

## Rationale

- Zero new dependencies; full control over `AxSelector` semantics
  (role/name matching, app pruning, depth caps).
- `*_build_cache` calls batch property fetches and avoid the IPC-slow
  naive walk the substrate research flags.
- COM apartment + element-proxy lifetime hazards are managed in one
  place (the leg impl), never on tokio executor threads.

## Rejected alternatives

- `xa11y-windows` — locator API is ergonomic but adds a dep for
  semantics `AxSelector` already encodes; keep it un-adopted until
  WI-0014 (macOS), where it's the only viable path.
- Raw `windows::Win32::UI::Accessibility` bindings — more unsafe surface
  for no capability gain over the maintained crate.

## Risks

- A wedged UIA provider can hang a query — hence the worker-thread +
  timeout + blacklist, not in-line calls.
- UIA proxies stale quickly; resolve extracts bounds/name eagerly and
  never retains proxies across turns.
