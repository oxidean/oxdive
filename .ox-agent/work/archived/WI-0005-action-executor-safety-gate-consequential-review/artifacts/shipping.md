# WI-0005 shipping — safety gate + takeover detection

## What ships

- **`oxdive-core/src/safety/`** — `SafetyGate` (pure verdict machine),
  `ActionClass`/`Grant`/`Verdict`/`ReviewRequest`, `GateRunner` +
  `GateOutcome` (`executed`/`review`/`approved_tail`/`pending_tail`/
  `dropped`), `InjectionSignal` + `flag_suspicious`.
- **Substrate `InputEvents` leg** (renamed from `Hotkey`) — one rdev
  listener emits `Chord` + `Activity`; `ActuationLog` (shared with the
  input leg) suppresses synthesized echoes ~50 ms; `record_span` covers
  `Type` tails. Portal leg emits `Chord`-only.
- Chords unchanged: 0 = `Ctrl+Alt+Space` summon, 1 = `Esc`×2 stop.
- Commits: `929ea96` (impl) + `93412ab` (review fixes).

## Ship-readiness

- 81 tests green (19 gate, 36 substrate, 15 schema, 11 executor);
  3 display-gated ignored locally (CI xvfb is the gate).
- `clippy -D warnings` 0, `fmt` clean, `deny` all-ok, `doc` clean,
  `cargo check -p oxdive-core --target x86_64-pc-windows-msvc` green.
- Spec promoted to `context/specs/`; four ADRs recorded.

## Rollback

`git revert 929ea96 93412ab` — the gate is additive (new module +
renamed leg); nothing outside `computer/` + `safety/` consumes it.
Reverting restores `Hotkey`/`hotkey_events()` naming with no state
migration (grants are session-scoped, nothing persisted).

## Known limits (documented, not blockers)

- No consumer wired yet — WI-6's session loop is the first caller
  (`Event::Permission` render + `approved_tail` resubmission).
- Takeover detection X11-only; Wayland = `Chord`-only (ADR-documented).
- `blocking_send` for `Chord` can stall the rdev thread on a wedged
  consumer (bounded, sacred-channel contract).
- Injection guard is a pattern hook; model-side screening is a
  provider-WI concern.
- `"*"` app grant is broad on AX-less backends (ADR-accepted).
