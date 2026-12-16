# WI-0004 discovery — floating bar UI (summon, prompt, session view, stop/pause)

## What exists

- **`InputEvent` leg** (`computer/mod.rs:30`): `Chord(0)` = summon,
  `Chord(1)` = Esc×2 stop, `Activity` = raw user input (takeover).
  `Computer::input_events()` → `Option<mpsc::Receiver<InputEvent>>`.
  Session already halts on `Chord(1)` (`session.rs:223`); `Chord(0)`
  is explicitly reserved for the bar ("Other chords (summon = 0)
  belong to the bar (WI-4)" — `session.rs:230`).
- **`UiSink` trait** (`session.rs:54`): `review(req) -> bool`,
  `ask(q) -> String`, `chunk(text)`, `status(SessionStatus)`,
  `warn(msg)`. `ConsoleSink` is the interim impl; WI-4 replaces it
  with a channel-backed `BarUiSink` — same bridge shape as
  `GpuiOverlay` (bounded channel, never blocks the loop).
- **GPUI app ownership** (`main.rs:127`): `run_with_display` already
  runs GPUI on the real main thread + SessionLoop on a spawned
  thread. The bar shell (no-args `oxdive`) is a different binary
  path — a persistent app hosting the bar window, not a one-shot
  session.
- **Overlay** (`ui/overlay/`): WI-0003's per-display LayerShell/PopUp
  windows + `GpuiOverlay` — the bar session reuses `open_overlay` in
  the same `App` run.
- **Placeholder** (`ui/mod.rs:49`): `run_bar_placeholder` — plain
  `WindowOptions::default()` window ("OxDive" label). Replaced by WI-4.

## GPUI 0.3 mechanics (verified in vendored source)

- **Text input** = `EntityInputHandler` (`input.rs:26`) — the full
  IME-aware contract: `text_for_range`, `selected_text_range`,
  `marked_text_range`, `unmark_text`, `replace_text_in_range`,
  `bounds_for_range`, `text_for_selection_range`. A prompt field is a
  real implementation task, not a widget call — no `TextInput`
  component ships in gpui 0.3 core.
- `canvas`, `div`, `Styled` cover chrome; `actions!` + `on_action`
  for Enter/Escape; `FocusHandle` for focus.
- `WindowKind::PopUp`/normal window for the bar itself; summon shows
  the window (hide/show vs recreate — decide at brainstorm).
- `WindowHandle`/window lifecycle: dropping `Task` cancels it
  (hard-won WI-3 lesson — long-lived tasks must be `mem::forget`'d
  or held in the surface struct).

## Open questions for brainstorm

1. **Shell topology** — one persistent `App` hosting bar + overlay
   windows, or bar-only app spawning a session subprocess?
2. **Summon** — Chord(0) listener outside a session: the same
   `input_events()` leg, consumed by the bar app itself (session gets
   no receiver when bar owns it? two listeners or one shared?).
3. **Prompt field** — hand-rolled `EntityInputHandler` (full IME
   contract) vs minimal char-append key handler for v1.
4. **Session view** — transcript surface: scrolling text list fed by
   `UiSink::chunk`; `review`/`ask` → inline approve/reject row vs
   blocking modal?
5. **Stop/pause** — bar button → `session.cancel()` + `gate.halt()`
   (same as Chord(1)); pause is Activity-driven today — does the bar
   expose a manual pause toggle?
6. **CLI shape** — `oxdive` (bare) = bar shell; `oxdive run` stays
   the one-shot headless path.

## Risks / findings

- Two `input_events()` listeners can't share one `mpsc::Receiver` —
  decide who owns it (bar owns always; session borrows via clone of
  the receiver? receiver isn't cloneable → restructure: bar listens
  and forwards Activity to the session via its own channel, or the
  session leg is created per-session and bar suspends its listener).
- Wayland global hotkey: InputEvents leg on portal/Wayland "emits
  Chord only" — verify summon works on WSLg (XWayland path does).
- `review`/`ask` in GUI = the bar's modal/inline choice — ConsoleSink
  blocks on stdin; BarUiSink must park the future until the user
  clicks (oneshot inside the sink).
