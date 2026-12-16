# Decision: bar shell topology and input-events ownership

Status: accepted 2026-12-15 (WI-0004 specification).

## Decision

- **One persistent `App`** (bare `oxdive`) hosts the bar window for
  process life; sessions spawn on spawned threads inside it. Overlay
  windows (WI-0003 `open_overlay`) join the same `App` on session
  start.
- **The shell owns the `input_events()` leg** for process life. Each
  session receives a *proxy* `mpsc::Receiver<InputEvent>`: the shell's
  reader task intercepts `Chord(0)` (summon = bar hide/show) and
  forwards `Activity`/`Chord(1)` to the live session.
- **Bar stop = synthetic `Chord(1)`** into the session proxy — one
  halt path shared with the real hotkey; no second cancel wire.
- **Summon = hide/show** (`cx.activate(true)`), never recreate; Esc in
  the field hides. Plain `WindowKind` — the bar is a normal focused
  window, not a layer-shell surface.
- **Headless bare launch** exits "`bar:false` — no usable display";
  `oxdive run` covers headless one-shots.

## Rationale

- `input_events()` receivers are not shareable and two OS listeners
  would double-report chords or fail; a shell-level forwarder keeps one
  authoritative leg.
- Feeding `Chord(1)` reuses the verified halt path (session.cancel +
  gate.halt) instead of inventing a bar-only cancel.
- Hide/show preserves window state (transcript, caret) across summons;
  recreating loses it.

## Rejected

- Session subprocess per prompt — loses the shared `App` (overlay and
  bar can't coexist), adds IPC for every UiSink op.
- One `input_events()` per session — rdev-style listeners aren't
  guaranteed to coexist; Chord(0) summon must also work *between*
  sessions when no session exists.
- LayerShell bar — steals focus semantics + positioning is anchor-based,
  wrong for a summonable prompt box.

## Risks

- Wayland global hotkey depends on the InputEvents leg emitting `Chord`
  outside a session — portal backends only guarantee Chord events;
  verified on the dev box, degrade = bar stays visible (no summon).
