# WI-0004 spec — floating bar UI (summon, prompt, session view, stop/pause)

## Intent

Bare `oxkite` becomes the persistent shell: a slim always-available bar
summoned by `Chord(0)` (the existing hotkey leg), hosting a real prompt
field; submitting a prompt spawns the SessionLoop on its tokio thread
with a `BarUiSink` (transcript + status + review/ask in-window) and the
WI-0003 overlay surface. Stop halts via the same path as `Chord(1)`.

## Decisions carried (ADRs land in this stage)

1. **One persistent `App`, one input-events owner.** The shell App owns
   the `input_events()` listener for process life. Each session gets a
   *proxy* `mpsc::Receiver<InputEvent>` the shell feeds: the real-leg
   reader task forwards `Activity`/`Chord(1)` to the live session and
   intercepts `Chord(0)` for summon. Rationale: `input_events()`
   receivers aren't shareable; two rdev/X listeners would double-report
   or fail.
2. **Prompt field = real `EntityInputHandler`, single-line.** GPUI 0.3
   ships no TextInput widget; a minimal char-append key handler has no
   selection/paste/IME. v1 implements the full trait over a single-line
   document — IME/marked-text stubs are honest (`marked_text_range`
   → `None`, `unmark_text` no-op) not fake.
3. **Review/ask = inline card, parked oneshot.** `BarUiSink::review`/
   `ask` send a request to the bar window and park a `oneshot`
   receiver; the Approve/Reject buttons (and the prompt row for `ask`)
   resolve it. Never blocks the session thread on the UI.
4. **Stop = synthetic `Chord(1)`; pause stays takeover-driven.** The
   bar's stop button feeds `Chord(1)` into the session's proxy channel —
   one halt path, no second cancel wire. A manual pause button that
   injects `Activity` would fight the quiet-time auto-resume; deferred
   to steering polish (WI-0010).
5. **Summon = hide/show, not recreate.** The bar window lives for app
   life; `Chord(0)` toggles visibility + focus (`cx.activate(true)`).
   Esc in the field hides. Window kind: normal `WindowOptions` with
   `focus:true` + centered — LayerShell is wrong (it'd overlap work and
   steal positioning semantics); topmost styling is compositor-managed.
6. **CLI**: `oxkite` = shell; `oxkite run …` = one-shot (unchanged).
   Shell session config: `OXKITE_MODEL`, `OXKITE_BASE_URL`,
   `OXKITE_PROVIDER`, `OXKITE_VISION` env vars → `SessionCfg`.

## Contracts

1. **`BarUiSink: UiSink`** — cloneable handle over a bounded channel
   (`OVERLAY_CHANNEL_CAP`-sized) to the bar entity: `chunk`/`status`/
   `warn` enqueue `UiOp`s; `review`/`ask` enqueue + park a `oneshot`.
   Channel closed → review → `false`, ask → `""` (safe defaults).
2. **`BarState` (pure model, no gpui types)** — `mode: Idle|Running`,
   `transcript: VecDeque<Line{kind,text}>` (cap ~500, drop-oldest),
   `status: SessionStatus`, `pending: Option<PendingUi>` (`Review{i}|
   Ask{q}`). Ops applied deterministically → unit-testable.
3. **`PromptInput: EntityInputHandler`** — single-line buffer, caret +
   selection, Enter submits (`on_action`), Esc hides bar.
4. **Shell wiring** — `open_shell(cx)`: bar window + input-events
   reader task + session registry (`Option<SessionHandle{done_rx,
   proxy_tx}>`). Session spawn: bar hands prompt text → spawns
   `run_session(cfg, text, BarUiSink, proxy_rx)` on a std::thread with
   its own tokio runtime (same ownership as `run_with_display`).
   Overlay windows open on session start in the same `App`.
5. **Headless degrade** — no display/backend → `run_bar_placeholder`
   message unchanged? No: bare `oxkite` headless prints
   "`bar:false` — no usable display" and exits non-zero (a persistent
   shell can't degrade to console — that's what `run` is for).

## Out of scope

- Manual pause toggle (WI-0010 steering polish), transcript markdown/
  rich rendering, settings UI, guide-mode affordances (WI-0007),
  multi-session tabs, window drag/reposition polish, system tray.

## Acceptance criteria

- [x] `BarState` model ≥8 hermetic tests: chunk/status/warn ops,
      transcript cap drop-oldest, pending review/ask resolution.
- [x] `BarUiSink` tests: ops land; review/ask oneshot resolves on
      click-path; closed channel → safe defaults (false/"").
- [x] `PromptInput` single-line: char insert, backspace, caret move,
      Enter submits, Esc hides — unit-testable pieces extracted
      (`edit`/`submit` helpers independent of IME plumbing).
- [x] Summon: `Chord(0)` toggles bar visibility; `Chord(1)` and the
      stop button share the halt path into the session proxy.
- [x] Submitting a prompt spawns the session thread; transcript/status
      render in-window; session end returns bar to Idle.
- [x] Overlay windows join the same `App` on session start.
- [x] Headless bare run exits with the `bar:false` message.
- [x] `cargo clippy -- -D warnings` clean on touched code; spec_impact
      declared; env-gate convention followed for display tests.
