# WI-0005 implementation plan

Spec: `artifacts/spec.md`. ADRs: safety-gate-placement, approval-model,
takeover-detection, gate-ownership.

## S1 — `oxdive-core/src/safety/` types + `SafetyGate`

Files: `src/safety/mod.rs` (+`lib.rs` export).

- `ActionClass::{Pointer,Drag,Scroll,Type,Key}` + `from(&Action)`.
- `Grant`, `Verdict`, `ReviewRequest`, `InjectionSignal`,
  `flag_suspicious(&str)` (pattern list).
- `SafetyGate` state machine: `decide` / `approve` / `deny` / `halt` /
  `takeover_active`; grants `HashSet<Grant>`; halted terminal.

Tests (in-module): decide matrix, grant hit on same class+app,
halt→deny, takeover deferral, injection flag positive/negative.

## S2 — `GateRunner` glue

Files: `src/safety/runner.rs`.

- `GateOutcome { executed, review, approved_tail }`; `process` maps
  `ExecRecord`s: `Executed`/`Control` pass through, `NeedsReview` →
  `decide` → allow→tail / NeedsUser→`ReviewRequest` / deny→drop.
- `approved_tail` ordering = batch order; terminal on halted gate.

Tests: the spec's `[click, type(c), key]` cycle incl. resubmission
order; deny drops tail; halted gate yields empty tail + terminal
records.

## S3 — substrate `InputEvents` refactor

Files: `computer/mod.rs`, `linux/{mod,x11,portal,wayland_wlr}.rs`.

- `InputEvent::{Chord(u32), Activity}`; `Hotkey`→`InputEvents` trait
  (`listen()` unchanged shape); `ActuationLog` shared ring buffer
  (`Arc<Mutex<VecDeque>>`, cap 512).
- `x11.rs`: `RdevInputEvents` — one rdev thread → ChordTracker +
  activity detector (suppress on ActuationLog match ≤50 ms);
  `X11Input` records each synth event kind+instant.
- `portal.rs`: `PortalInputEvents` — `Chord` only.
- `linux/mod.rs`: wiring rename; `hotkey_events()`→`input_events()`.

Tests: ChordTracker activity emission + suppression (synthetic rdev
feed, fake log); Esc×2 regression; update the display-gated test to
`input_events()`.

## S4 — gate sweep

`fmt` / `clippy -D warnings` / `test` / `doc` / `deny check` /
`cargo check -p oxdive-core --target x86_64-pc-windows-msvc`.

## Sequencing notes

S1+S2 land together in core (S2 depends on S1 types but both are one
compile unit — tests still written per stage). S3 is bin-side,
independent of S1/S2 — can interleave but one commit each. S4 last.
