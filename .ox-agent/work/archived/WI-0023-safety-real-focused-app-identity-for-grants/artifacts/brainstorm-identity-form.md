# Brainstorm — identity string form + canonicalization

## What each leg can produce
- AT-SPI: app accessible `name` ("Firefox"), or the D-Bus destination
  (":1.42" — unique per connection but unstable across restarts,
  and leaks bus internals).
- UIA: process name ("firefox.exe") via CurrentProcessId, or UIA
  element's localized app name.
- macOS: focused_app element name/title.

## Options

### A. Raw platform name, lowercased (chosen)
Whatever the platform calls the app, `.to_lowercase()`.
- + Human-legible in review UI ("approve clicks in firefox").
- + Same app → same string in-session on all three legs.
- − "firefox" vs "firefox.exe" differ cross-platform — grants are
  session+machine scoped so cross-platform equality is a non-goal.

### B. Structured identity (bundle id / desktop-file / exe path)
- + Precise; survives renames.
- − Availability varies wildly (no bundle id on AT-SPI without
  extra queries; desktop-file id needs XDG lookup); over-built for
  a session-scoped HashSet key.

### C. PID-keyed
- + Unambiguous.
- − PID reuse risk within a session is real but tiny; the bigger
  problem: review UX can't show the user "pid 4421" meaningfully,
  and multi-process apps (browsers) produce different pids for
  different windows → grant misses.

## Recommendation
A — lowercase platform app name. Document that identity is
best-effort/session-scoped; same-session grants only.

## `on_permission` note
The `Event::Permission` path (session.rs:645) should use the same
`focused_app()` result — a permission grant lands on whatever app is
focused, same as a batch review.
