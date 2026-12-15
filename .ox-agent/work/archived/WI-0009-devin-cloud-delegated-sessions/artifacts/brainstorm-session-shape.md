# Option analysis — delegated session shape

How `DevinCloudSession` maps onto the `Session` SPI.

## Option A — plain Session impl, `prompt()` creates the session (RECOMMENDED)

`Provider::start` returns a `DevinCloudSession` holding cfg only;
`prompt(prompt)` does `POST /sessions`, stores `session_id`, spawns the
poll task. `steer()` = `POST /messages`. `cancel()` = cancel endpoint.
- ✅ Zero SPI changes — the same trait serves every transport, per
  `provider-spi.md`.
- ✅ `SessionLoop` needs zero changes — events drive the bar.
- ✅ `prompt.observation`/`results` are simply ignored — transport
  semantics, already allowed by the trait.
- ⚠️ `prompt()` before a session exists is the only create point; a
  second `prompt()` mid-run = steer (document the contract: loop only
  prompts once today, but the impl should treat prompt-while-live as
  steer for robustness).

## Option B — eager create in `start()`

`start()` POSTs the session immediately; `prompt()` becomes steer-only.
- ❌ Breaks the SPI contract — `start` takes `SessionCfg`, not the task
  text; the task arrives via `prompt`. Would need the task smuggled
  through `extra` — wrong layer.
- ❌ Empty-prompt sessions if the loop ever starts without a task.

## Option C — new trait method (`DelegatedProvider`)

A parallel trait for remote-execution providers.
- ❌ Fragments the SPI for zero benefit — `Session` already tolerates a
  provider that never emits `ActionBatch`; the bar renders delegated
  status the same way. Rejected per the provider-spi ADR's one-shape rule.

## Recommendation

Option A. The delegated nature is expressed *through* the event stream
(no `ActionBatch`) rather than through types.
