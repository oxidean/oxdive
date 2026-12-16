# Decision: `focus_path` reports the deepest determinable prefix

Status: accepted 2026-12-16 (WI-0021 brainstorming).

## Decision

Each leg targets element-level focus but returns the deepest
determinable prefix — `["application","frame","edit"]` ideal,
`["application"]` when only the app tier resolved. `None` means
*nothing* determinable (no focused app, headless, query failure).

## Rationale

- Value ordering for the model is app > window > element — the cheap
  degrade still answers "what has focus".
- All-or-nothing would blank the common macOS case (app free, element
  states maybe unpopulated).

## Rejected

- All-or-nothing — loses the 80% answer.
- App-only always — under-delivers where element focus is free (UIA,
  AT-SPI).

## Risks

- A partial path could be misread as complete — mitigated by the
  model-visible `[accessibility-tree]` already naming nodes; the path
  is positional, not exhaustive.
