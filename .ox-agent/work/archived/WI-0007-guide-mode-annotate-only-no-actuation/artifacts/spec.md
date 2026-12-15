# WI-0007 spec — Guide mode (annotate-only, no actuation)

covers:
  - crates/oxdive-core/src/session_mode.rs
  - crates/oxdive-core/src/lib.rs
  - crates/oxdive/src/session.rs
  - crates/oxdive/src/provider/compat/history.rs
  - crates/oxdive/src/main.rs
  - crates/oxdive/src/ui/bar/shell.rs

## Intent

Add SkyDive's **Guide** mode: the observe→think→annotate loop runs fully —
frames, AX grounding, provider turns, overlay annotations, conversation —
but **no actuation action ever reaches an input leg**. Guide vs Do is a
session property selected at launch.

## Contracts

1. **`SessionMode`** (`oxdive-core::session_mode`): `#[derive(Clone, Copy,
   PartialEq, Eq, Debug, Default)] pub enum SessionMode { #[default] Do,
   Guide }`. Serde-serializable (`snake_case`) for future config/event use.
2. **Actuation classifier** (`oxdive-core`): `Action::is_actuation() ->
   bool` — `true` for `LeftClick|RightClick|DoubleClick|MiddleClick|Move|
   Drag|Scroll|Type|Key`; `false` for `Annotate|ClearAnnotations|
   PointerEmphasis|AskUser|RequestPermission|Done|Unknown`. `PointerEmphasis`
   is **not** actuation (overlay attention cue) regardless of its
   `consequential` flag.
3. **`SessionLoop`**: `new(..., mode: SessionMode)` — appended before the
   trailing `vision: bool` is acceptable only if a config struct isn't
   already the convention; check call sites and pick the least-churning
   signature. Mode is immutable for the session's lifetime.
4. **Batch filter** (`SessionLoop::on_batch`): when `mode == Guide`, before
   `run_batch`/`run_approved`, partition `batch.actions`:
   - `a.is_actuation() && a.target().is_some()` → rewrite to
     `Action::PointerEmphasis` at that target (executed via overlay leg in
     the normal path), and force that action's `Outcome.ok = false` with
     `detail = "guide mode — shown on screen, not performed"`.
   - `a.is_actuation() && a.target().is_none()` → not dispatched anywhere;
     produces the same not-executed `Outcome` row only.
   - non-actuation → unchanged.
   Emphasis is dispatched to the overlay **directly** (never through the
   executor) — rewrites can't contaminate resubmission tails. `Target::Ax`
   anchors pass to the overlay as-is (it resolves via `bounds_hint` — the
   same treatment `PointerEmphasis` gets in Do mode); Ax-targeted rows
   report "pointed at target when resolvable" rather than claiming shown.
   `Action::target()` helper (`Option<&Target>`) added to `oxdive-core`
   covering the pointer-target variants; `Type`/`Key` return `None`.
   `Drag` anchors its emphasis at `from` (the drag origin).
5. **Outcome honesty**: every model-emitted actuation action produces
   exactly one `Outcome` in the `TurnResult`, `ok:false`, so the provider
   sees non-execution and can restate in prose. Overlay-side effects of
   the rewrite are additional `Outcome`s as normal.
6. **Prompt preamble** (`compat/history.rs` or wherever the system message
   is built): guide sessions append — verbatim intent — "GUIDE MODE: you
   are guiding the user, not acting. Emit only annotate,
   pointer_emphasis, clear_annotations, ask_user, and done actions. Do
   not emit click, key, type, scroll, drag, or move actions — they will
   not be executed; describe the step and point at the target instead."
7. **Capability check**: `caps.input == false` is permitted when
   `mode == Guide` (mode evaluated before the input-leg requirement).
   `caps.capture`/`caps.ax` requirements are unchanged.
8. **CLI**: `oxdive run --guide` sets `RunCfg.mode = Guide`. Help/usage
   strings mention both modes.
9. **Status surface**: `SessionStatus`/`UiSink` shows "Guide — describing
   only" (or mode tag) so the user always knows actuation is disabled.

## Out of scope

- Mid-session Guide↔Do flip (WI-10; enum is designed for it).
- Bar affordance for mode selection beyond trivial (`?`-prefix or flag
  passthrough — allowed, not required).
- Provider-specific guide tuning per adapter.

## Acceptance criteria

- [x] `SessionMode` enum exists in `oxdive-core`, serde-tagged, `Do` default.
- [x] `Action::is_actuation()` + `Action::target()` exist and are unit-tested
      for every variant incl. `PointerEmphasis == false`.
- [x] Guide `on_batch`: `FakeComputer` receives **zero** `act` calls across
      mixed batches (test).
- [x] Guide `on_batch`: targeted actuation emits `PointerEmphasis` to the
      overlay leg + `ok:false` outcome; untargeted actuation emits only the
      `ok:false` outcome (tests).
- [x] Non-actuation actions execute unmodified in Guide (test).
- [x] Do mode behavior is byte-for-byte unchanged (existing tests green).
- [x] Provider request in Guide contains the guide preamble (compat unit
      test on history construction).
- [x] `oxdive run --guide` parses; `--help` documents it.
- [x] `caps.input == false` + `--guide` launches; same caps + Do refuses
      (existing refusal path unchanged).
- [x] Status line surfaces the active mode.
- [x] `cargo test --workspace` green; clippy `-D warnings`; fmt; deny; doc.
