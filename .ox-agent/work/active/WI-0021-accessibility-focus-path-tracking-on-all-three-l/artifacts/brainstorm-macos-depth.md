# Brainstorm — macOS focus depth via xa11y

The provider trait gives `focused_app()` free. Element focus needs more.

## Option A — focused_app + element states walk (recommended)

1. `provider.focused_app()` → frontmost app `ElementData` → app segment.
2. If `ElementData.states.focused` is populated by
   `find_elements`/`get_children` (verify — `xa11y-core/app.rs:878`
   exposes the flag), scan the focused app's subtree for the focused
   element → extend path; parent-chain gives intermediate segments.
3. States absent → path stops at app.

No FFI beyond what xa11y already wraps; degrade is structural.

## Option B — AXFocusedUIElement attr walk

Drop to `AXUIElementCopyAttributeValue(app, "AXFocusedUIElement")` then
`AXParent` up the chain (pattern exists inside xa11y-macos `ax.rs:884`,
private). Requires either an upstream API or direct core-graphics-ax
bindings in-tree — new unsafe surface for one attribute read.

## Option C — app-level only

`focused_app()` → `["application"]`. Same endpoint as A's degrade but
never tries deeper — leaves the common case (focused element *is*
populated) unclaimed.

## Resolution direction

**A**, with B as fallback if states prove unpopulated at impl time —
decided by an ADR note, not spec hedging. C only if both fail.
