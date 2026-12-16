# WI-0018 discovery — observe() partial-failure degrade

## Finding (smoke-verified)

On WSLg, xcap capture fails `xcb protocol error` (XWayland root has no
readable framebuffer). `LinuxComputer::observe` propagates that via
`c.frame(...).await?` (linux/mod.rs:117) — the whole `Observation`
dies: the AX tree that would have carried real content is dropped,
and `SessionLoop`'s `.ok()` (session.rs:270, :534) turns the Err into
`None` silently. The model ran blind *and uninformed* — the smoke's
"No live screenshot was provided" hallucination adjacent behavior.

Same bug in all three substrates:

- `linux/mod.rs:117` — `?` on frame error
- `windows/mod.rs:138` — identical `?`
- `macos/mod.rs:171` — identical `?`, PLUS line 175-180: ungranted
  capture leg `return Err(Unsupported)` with grant context (spec
  contract 2 wants the loudness but it still nukes ax+displays)

Secondary silent channel: AX failures already degrade `.ok() → None`
in every impl — invisible to user AND model.

## Surfaces

- `Observation { frame, ax, displays }` (core/computer.rs:98) —
  comment already says "Optional channels reflect capability" —
  failure state has no representation.
- Callers: `session.rs:262-270` (initial observe) and `:526-534`
  (post-act re-observe) — both `.ok()` the whole call.
- `FakeComputer.observations: VecDeque<Result<Observation>>`
  (fake.rs:100) — queue-based seam, injects Err + partial Obs.
- `UiSink::warn` exists — `[warn]` lines + journal already built.

## Design space (for brainstorm)

### Warning representation

- **A. `Observation.warnings: Vec<String>`** — degrades become
  first-class data; providers serialize obs → the model *sees* its
  blindness for free (SkyDive-parity: a blind model should know it's
  blind so it falls back to AX instead of hallucinating). Loop also
  `ui.warn()`s each entry. One core-type addition, all impls updated.
- **B. Side-channel `Computer::warnings()`** — rejected: ordering vs
  the observe() result gets racy; the warning belongs to the
  observation it degraded.
- **C. Err stays, partial info lost** — status quo, rejected outright.

### Surfacing policy (with A)

- **Loop**: `ui.warn()` each new/changed warning (dedupe identical
  consecutive warnings across turns — capture fails every turn on a
  dead leg and shouldn't spam).
- **Provider**: warnings ride inside the serialized Observation →
  model-visible automatically. JsonPrompt mode needs them folded
  into the text payload too (its serializer may skip struct fields —
  verify at specify).
- **Recovery**: a warning that clears between turns could emit a
  quiet "capture recovered" note — nice-to-have, not required.

### macOS ungranted case

Spec contract 2 keeps its loudness but becomes a *warning* instead
of a hard Err when ax was also requested — ax+displays still return.
When `hint.frame` is the ONLY requested channel, the Unsupported Err
still propagates (nothing else to return).

## Acceptance shape

- Linux/Windows/macOS: frame error → `frame: None` +
  `warnings["capture failed: {e}"]` + ax+displays still populated.
- AX error → `ax: None` + `warnings["ax tree failed: {e}"]` (replaces
  silent `.ok()`).
- Loop warns each new warning once; identical repeats stay quiet.
- e2e: FakeComputer enqueues a warning-bearing Observation → UI
  journal sees the warn; scripted provider's journaled Prompt shows
  the warning reached the model.
- Real check: `oxdive run` on WSLg w/ `--vision` now completes an
  AX-informed session instead of running blind-silent.
