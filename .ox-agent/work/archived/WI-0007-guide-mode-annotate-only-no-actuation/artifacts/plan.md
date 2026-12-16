# WI-0007 implementation plan — Guide mode

## S1 — Core types: `SessionMode` + `Action` helpers (red→green)

- New `crates/oxdive-core/src/session_mode.rs` — `SessionMode{Do,Guide}`,
  serde snake_case, `Do` default; re-export in `lib.rs`.
- `Action::is_actuation()` and `Action::target() -> Option<&Target>` in
  `action.rs` covering all pointer-target variants (`Drag` → first path
  waypoint else its `target` field per actual shape — check `DragArgs`).
- Tests: classifier per variant (`PointerEmphasis==false`, `Annotate==false`,
  all nine actuation variants `true`); `target()` Some/None coverage.
- Gate: `cargo test -p oxdive-core` green.

## S2 — SessionLoop guide filter (red→green)

- `SessionLoop::new` gains `mode: SessionMode` (extend the arg list; update
  all call sites incl. tests and `main.rs`).
- `on_batch`: when Guide, partition+rewrite per spec contract 4 — needs a
  small `guide_partition(actions) -> (Vec<Action> rewritten, Vec<usize>
  suppressed_idx)` helper kept free of async for hermetic tests; the
  outcome-override table (`ok:false` on the original action's row) is
  applied when `ExecRecord`s are folded into the `TurnResult`.
- Ordering: `resolve_action` runs first (existing path), then partition.
- Tests on `FakeComputer` + scripted `Session`: (a) mixed batch → zero
  `act` calls, emphasis reached overlay, results carry the not-executed
  rows; (b) untargeted `Key`/`Type` → only not-executed rows; (c) pure
  annotate batch unmodified; (d) Do-mode regression — existing tests.
- Gate: `cargo test -p oxdive session` green.

## S3 — Prompt preamble + capability ordering (red→green)

- Guide preamble appended to the system message where `history.rs` builds
  it — thread `SessionMode` into the history builder (or set at session
  start on `CompatSession`).
- Compat unit test: guide-mode request's system message contains the
  preamble; do-mode does not.
- `main.rs`: `--guide` flag → `RunCfg.mode`; caps check permits
  `input==false` iff `mode==Guide`; usage text updated.
- Gate: `cargo test -p oxdive compat` green; `oxdive run --help` shows flag.

## S4 — Status surface + wiring + full gate

- Mode tag in `SessionStatus`/startup transcript line ("Guide — describing
  only"). Bar `?`-prefix stretch: only if ≤20 lines in `shell.rs`/`state.rs`.
- Full gate: fmt, `clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo doc`, `cargo deny check`, windows
  `oxdive-core` check (untouched by this WI but re-verify).
- Commit: `feat(WI-0007): guide mode — annotate-only sessions`.
