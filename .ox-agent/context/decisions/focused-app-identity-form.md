# ADR — app identity string form

## Status
Accepted — WI-0023 brainstorm A.

## Decision
Identity = the platform's app name lowercased. AT-SPI: accessible
`name` of the app node. UIA: process name (`firefox.exe`). macOS:
focused app element `name`.

## Consequences
- Grants are session+machine scoped — cross-platform equality
  ("firefox" vs "firefox.exe") is a non-goal.
- PID-keyed identity rejected: multi-process apps miss grants and
  review UX can't display pids meaningfully.
- Structured ids (bundle/desktop-file) rejected: availability is
  inconsistent and the key only lives in a session-scoped HashSet.
