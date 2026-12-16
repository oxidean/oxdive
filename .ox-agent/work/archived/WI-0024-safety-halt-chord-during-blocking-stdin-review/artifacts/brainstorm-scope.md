# Brainstorm — scope edges

## Which call sites
- Batch review (`session.rs` run_batch path) — primary.
- `on_permission` review — same hazard, same wrap.
- `ui.ask` — identical blocking-stdin shape; same helper, returns
  `Option<String>` (None = halted). Cheap to include; leaving it
  blocking would keep a reachable unhaltable path.

## What halt does on the review site
Identical to the main Chord(1) arm: warn, `session.cancel()`,
`gate.halt()`, status Done, return Done. A denied review is
different — deny leaves the gate alive; halt is terminal.

## Non-goals
- No UiSink trait change; no new InputEvent variants.
- Bar-mode halting benefit comes free (same wrapper) — noted, not
  separately specced.
