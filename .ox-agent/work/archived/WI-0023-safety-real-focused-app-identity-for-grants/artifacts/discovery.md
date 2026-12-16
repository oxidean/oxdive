# WI-0023 discovery — real focused-app identity for grants

## The hardcode (the whole problem)

`crates/oxdive/src/session.rs:449` — `let app = "desktop";` feeds
`GateRunner::process(records, &self.gate, app)` and
`gate.approve(&req.action, app)` at :509. `on_permission` (:645)
approves with the same literal. The `Grant { action_class, app }`
keying in `safety/mod.rs` is real and tested — but the loop always
asserts the focused app is the string "desktop", so grants are one
implicit global bucket and `set_app` is never called.

## What the gate wants

An app *identity string* stable enough to key grants: same app ⇒ same
string across a session; different apps ⇒ different strings. The
gate itself is pure — the loop owns sourcing (runner.rs:36's `app`
parameter is already an explicit identity).

## Where identity comes from per leg

- **AT-SPI**: WI-0021's two-tier focus query already locates the
  focused element inside one app's subtree — the app's `ObjectRef`
  is in hand; `ApplicationProxy`/accessible `name()` gives the
  app-provided name (e.g. "Firefox", "gnome-terminal-server").
  Cheap to piggyback: return (identity, path) from one query.
- **UIA**: focused element → `CurrentProcessId` → process name
  (sysinfo or Toolhelp) — deterministic identity.
- **macOS**: xa11y `focused_app()` already returns the app element —
  its `name`/title is the identity.

## Placement decision surface

- Contract: `Computer`-level `focused_app() -> Option<String>` vs
  folding identity into the existing focus query (AT-SPI gets it
  free; other legs need a distinct query anyway).
- Naming/canonicalization: raw app name vs normalized
  (lowercase? strip version?) — grant keys must compare equal for
  the same app within a session.
- Unknown/degrade: `None` → what does the loop pass the gate? The
  gate's `"*"` sentinel already models "unknown" — an unknown
  identity grants only against `"*"` grants (i.e. effectively
  re-prompts per app-unscoped approval — behavior decision needed:
  is `None`-identity safer-than-today or a regression?).

## Adjacent constraints

- `Grant.app` doc says `"*"` = unknown — `"desktop"` today isn't even
  using the sentinel; any fix should land on the documented sentinel
  semantics for unknown.
- `on_permission` (:645) must use the same identity source.
- Per-observation vs per-turn refresh cadence — focus can move
  mid-session; gate grants are session-scoped so a stale identity
  just misses a grant (re-prompts) rather than misfiring.
