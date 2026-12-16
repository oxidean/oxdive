# WI-0018 spec — observe() partial-failure degrade

covers:
- crates/oxdive-core/src/computer.rs
- crates/oxdive-core/src/fake.rs
- crates/oxdive/src/computer/linux/mod.rs
- crates/oxdive/src/computer/windows/mod.rs
- crates/oxdive/src/computer/macos/mod.rs
- crates/oxdive/src/session.rs
- crates/oxdive/src/provider/compat/mod.rs
- crates/oxdive/src/e2e.rs

## Intent

`observe()` currently has two silent failure modes: `frame()` errors
propagate via `?` (dropping the AX tree + displays that DID succeed —
WSLg smoke ran blind), and AX errors vanish via `.ok()`. Failures
become data (`Observation.warnings`), surfaces get loud, and the
model learns it's blind through the same payload.

## Contracts

### Observation.warnings (core)

`Observation { frame, ax, displays, warnings: Vec<String> }`.
Every `Computer::observe` impl builds warnings per failed channel:

- frame leg error → `warnings.push(format!("capture failed: {e}"))`,
  `frame: None`, ax+displays still populate.
- ax leg error → `warnings.push(format!("ax tree failed: {e}"))`,
  `ax: None` — replaces silent `.ok()`.
- leg absent (ungranted/unbuilt) → existing silent-None semantics
  for that channel, EXCEPT macOS's grant-context case below.

`Err` propagates only when every requested channel failed
(linux/windows: frame-error + `hint.ax=false` is the sole case;
macOS: ungranted capture + `hint.ax=false`).

### macOS grant-context downgrade

macos/mod.rs:175-180's `Err(Unsupported)` (spec contract 2, WI-0014)
becomes `warnings.push(grant-context string)` when `hint.ax` is also
requested. `Err` stands only when `hint.frame` is the sole channel —
preserving the contract's loudness without sacrificing the AX tree.
Amend the WI-0014 spec of record at promotion.

### Loop surfacing (session.rs)

`SessionLoop` holds `last_warnings: Vec<String>`. At both observe
sites (initial :262, re-observe :526): for each observation, every
warning not in `last_warnings` → `ui.warn(w)`; when a prior warning
clears → `ui.chunk("{channel} recovered")`. Identical warning sets
stay silent — dead legs warn once.

### Provider serialization (compat)

`user_message` gains: `if !o.warnings.is_empty() { parts.push(
Part::text(format!("[warnings]\n{}", o.warnings.join("\n")))) }` —
one line covers ToolCalls AND JsonPrompt modes (both ride
user_message). Other providers (guimodel/acp) already serialize the
Observation; warnings flow through their existing obs paths.

## Acceptance criteria

- AC1: Linux impl — inject frame Err (seam: a `cfg(test)`/test-only
  capture stub or the existing leg-abstraction): observe returns
  `frame:None` + ax populated + `warnings[0]` contains "capture
  failed".
- AC2: same for ax Err → `ax:None` + `warnings` has "ax tree failed".
- AC3: `hint.frame` only + frame Err → `Err` propagates (sole-channel
  rule).
- AC4: session.rs — FakeComputer queued warning-bearing Observation
  → UI journal has the `[warn]`; second identical Observation → no
  second warn; third Observation sans warnings → recovery chunk.
- AC5: compat — ScriptedSession's journaled Prompt shows
  `[warnings]` text part present in the user message (wiremock or
  unit-level on `user_message`).
- AC6: WSLg live check — `oxdive run --vision` against Ninfer
  completes a session where the model acknowledges via chunk or
  acts on AX-only input (non-gated, human-observable).
- AC7: macOS impl — ungranted-capture + `hint.ax` → warning not Err;
  `hint.frame` alone → Err (cfg-gated test arm exists already).

## Non-goals

- `screenshot`/`cursor_position` no-ops → WI-0019.
- Retry/backoff on transient capture failures (next observe() retries
  naturally each turn).
- guimodel/acp warning-payload formatting — flows through existing
  obs serialization; dedicated shaping only if a provider swallows it.

## Rollback

Revert the WI commit — warnings are additive; Err semantics narrow
(more resilient), no persisted state.
