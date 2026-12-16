# Decision: `xa11y` unified Provider for the macOS Ax leg

Status: accepted 2026-12-16 (WI-0014 brainstorming).

## Decision

Implement the macOS `Ax` leg on the unified `xa11y` 0.16 API
(`cfg(target_os = "macos")` resolves `xa11y-macos` — AXUIElement wrapper
with an exception-safe ObjC shim). The leg keeps our `Ax` trait shape;
`xa11y::Provider` calls (`list_apps`, `app_by_pid`, `focused_app`,
`find_elements`, `app_windows`) implement it. `Provider::new()` erroring
doubles as the `AXIsProcessTrusted` probe.

## Rationale

- Purpose-built for computer-use clients — locator engine maps onto our
  `AxSelector` (role/name/path) instead of a hand-rolled DFS.
- Bundles exception-safe ObjC shims, timeouts, element cache — all things
  a raw binding would re-implement badly.
- `accessibility_grant_instructions()` supplies WI-15's walkthrough copy.

## Rejected

- Raw `objc2`/`accessibility` bindings — re-implements xa11y's shim layer
  plus our selector DFS; strictly more unsafe for less capability.

## Risks

- `xa11y-macos` is the least battle-tested backend — mitigated by
  caps-false degrade on any provider error and a thin leg (swappable).
- Build script compiles `.m` ObjC — requires real macOS toolchain (CI).
