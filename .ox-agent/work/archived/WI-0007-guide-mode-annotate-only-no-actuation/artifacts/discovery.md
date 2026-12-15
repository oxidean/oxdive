# WI-0007 discovery — Guide mode (annotate-only, no actuation)

## Intent

SkyDive runs two modes (**research/skydive.md:15**): **Guide** — point at the
control, explain the steps, never actuate — vs **Do** — execute with the agent's
own cursor. WI-0007 adds Guide as a first-class session mode: the full
observe→think loop runs (screenshots/AX grounding, provider tool calls,
annotations, conversation), but no actuation variant ever reaches an input leg.

## What already exists (shipped code)

- **Action taxonomy splits cleanly** (`oxdive-core/src/action.rs`): actuation
  variants `LeftClick|RightClick|DoubleClick|MiddleClick|Move|Drag|Scroll|Type|Key`
  vs non-actuation `Annotate|ClearAnnotations|PointerEmphasis|AskUser|
  RequestPermission|Done|Unknown`. `Action::consequential()` already partitions
  on this basis — the mode filter has a ready-made classifier and needs no new
  `is_actuation()` concept (decision: derive from the same match arm set, not
  the `consequential` flag — `PointerEmphasis` carries a flag but is an overlay
  attention cue, not actuation).
- **`SessionLoop` is the single dispatch point** (`session.rs:on_batch`) — every
  provider batch flows through `run_batch`/`run_approved`. A mode field on
  `SessionLoop` intercepts before executor dispatch with no core changes.
- **Overlay is fully shipped** (WI-0003): `Annotate(kind,label,ttl,target)`,
  `PointerEmphasis`, `ClearAnnotations`, `set_actuating`. A Guide session's
  entire output surface already renders.
- **`Executor::run_batch` splits consequential** (WI-0005): in Guide mode the
  actuation subset never reaches it — enforcement sits *above* the gate, not in
  it (gate stays a review mechanism; mode is a session property).
- **`RunCfg`** in `main.rs` is where `--guide` lands; `SessionLoop::new` takes
  one more field.

## Design decisions to queue (brainstorm)

1. **Enforcement point.** Options: (a) prompt-only — inject "never actuate" into
   the system preamble (brittle: model can still emit actuation); (b) loop
   filter — drop actuation actions in `on_batch` (safe but silent); (c) both —
   prompt instruction + loop enforcement (defense in depth, SkyDive-consistent).
2. **Model-emitted actuation in Guide.** Options: (a) drop + `Outcome{ok:false,
   "guide mode: actuation disabled"}` result row → provider self-corrects;
   (b) auto-convert `Click(t)`→`Annotate`/`PointerEmphasis` at `t` — SkyDive's
   literal behavior ("point at the control"); (c) hybrid — annotate the target
   *and* report the actuation as not-executed in the result summary.
3. **Mode selection surface.** Launch-time `--guide` flag + `RunCfg.mode` vs
   mid-session flip ("do it for me" steer → Do). Mid-session switching needs a
   Session→loop mode-change event — WI-10 territory; WI-7 stays launch-time,
   with the enum designed so a toggle can later ride `Event::Steer`.
4. **Null-input operation.** Guide mode needs `observe()` but never `act()` —
   on wlroots Wayland (no input leg today) Guide can run where Do can't.
   Worth an explicit degrade: `ComputerCaps.input=false` + Guide → allowed.

## Feasibility verdict

Cheap, as planned — all surfaces exist. Work = one mode enum, one filter in
`on_batch`, prompt-preamble wording, CLI flag, status line ("Guide — describing
only"), tests at loop level with `FakeComputer` asserting zero `act` calls.
