# Brainstorm — how the loop learns the focused app

## Options

### A. `Computer::focused_app() -> Option<String>` — new contract method
A dedicated query on the Computer substrate, one impl per leg.
- + Simple, uniform, honest — each leg answers "what app is focused"
  with its best primitive.
- + Reusable — permission UX, logging, future policy all want this.
- − AT-SPI repeats part of focus_path's query (small: one
  CollectionProxy match + one name read per call, still bounded).

### B. Piggyback on `AxTree` — add `focused_app` field to the tree
tree() already runs per observation; extend AxTree with the identity.
- + Zero extra query cadence — identity arrives with every snapshot.
- − Conflates tree shape (a11y data) with identity (policy key);
  AxTree is a display contract, grants are a safety contract —
  different change cadences.
- − Gate update timing then depends on observe cadence.

### C. Reuse WI-0021's focus_path — derive app from path[0] (chosen where possible, but no)
focus_path[0] is the *role* of the focused element's root — "application",
not WHICH application. Carries no identity. Dead end — recording so
nobody relitigates it.

## Recommendation
A — `focused_app()` on the Computer trait, defaulted `None` for legs
without a source (Wayland portal leg can stay None → `*` degrade).

## Cadence
Loop refreshes once per GateRunner::process call site — i.e. each
batch that produced held actions, not per observation. Cheap enough
(≤2 bounded IPC per leg) and changes the semantics from "focus at
observe time" to "focus at decision time" — which is what the grant
is actually approving.
