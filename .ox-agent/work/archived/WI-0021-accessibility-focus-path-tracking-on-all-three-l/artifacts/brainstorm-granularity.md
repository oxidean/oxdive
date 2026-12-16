# Brainstorm — focus_path granularity

How deep should the path go?

## Option A — full element path, degrade gracefully (recommended)

Target the focused *element*: `["application","frame","edit"]`. When the
element tier is undeterminable (AT-SPI element query fails, macOS states
unpopulated), return the deepest determinable prefix — app-only
`["application"]` — rather than `None`.

- `Option` still distinguishes "couldn't determine anything" (headless,
  no focused app) from partial results.
- Model value ordering: app identity > window > element. Even the
  degrade answers "what has focus".

## Option B — all-or-nothing

`Some` only for a complete element path; else `None`.

- Honest but loses the cheap 80% case: on macOS the app tier is free and
  nearly always works while element states may never populate.
- `None` can't express "app known, element unknown" — the model sees a
  blank where a useful answer existed.

## Option C — app-level only

Only ever report `["application"]` (+ name via the node itself).

- Cheapest, but "focused button inside the dialog" is the real
  computer-use question — app-level alone under-delivers the field's
  purpose on the two platforms where element focus is free (UIA, AT-SPI).

## Resolution direction

**A** — deepest-determinable prefix, `None` only when nothing is
determinable. Matches the doc's "when determinable" wording tier by tier.
