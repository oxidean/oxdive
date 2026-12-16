# Option analysis — macOS AX leg shape

## A. `xa11y` unified Provider API (recommended)
`xa11y` (already a dep) re-exports `xa11y-macos` under cfg(macos). Its `Provider` trait:
`list_apps`, `app_by_pid`, `focused_app`, `find_elements` (locator engine: role/name/value/
path selectors — the same selector model our `AxSelector` uses), `app_windows`, element ops
(`press`, `focus`, `scroll_into_view`).

- Pros: purpose-built for computer-use clients; selector engine may map 1:1 onto our
  `AxSelector` (`role`/`name`/`path`) — `find_elements` could replace our manual DFS;
  permission error at `Provider::new()` doubles as the trusted-probe;
  `accessibility_grant_instructions()` gives WI-15's walkthrough text for free.
- Cons: new API to learn vs the `Ax`-leg trait we've written twice; richer surface invites
  scope creep; least-tested leg per PLAN.
- Cost: one leg wrapping `xa11y::connect()` → `Provider` calls mapping to `Ax` trait
  (`apps`, `tree`, `find`, `bounds`). The `Ax` trait stays — the question is what's inside.

## B. Raw `accessibility`/`AXUIElement` bindings (objc2)
Hand-roll `AXUIElementCopyAttributeValue` walks like `atspi.rs` does with zbus proxies.

- Pros: mirrors `atspi.rs` shape 1:1 — same DFS/resolve machinery reused.
- Cons: re-implements what xa11y already built (exception-safe shims, timeouts, element
  cache); objc2 AX calls are unsafe-heavy; duplicating our selector DFS *and* the binding
  layer is strictly more code for a worse result.

## Decision
**A** — xa11y inside the existing `Ax` leg trait. It is the purpose-built crate on the
platform where hand-rolling is most dangerous. If `find_elements` maps cleanly, use it for
`resolve` too; keep `Ax`-trait semantics so `resolve_action` stays provider-agnostic.
Risks carried: xa11y-macos is young — mitigate via caps-false degrade on any provider error,
and keep the leg thin so swapping to B later is a one-file change.
