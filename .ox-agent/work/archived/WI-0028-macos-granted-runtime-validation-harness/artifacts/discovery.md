# WI-0028 discovery — macOS granted-runtime validation harness

## Intent (PLAN.md backlog)
CI verifies compile/lint/unit with TCC-degrade asserts; nobody has run the
bar on a real Mac WITH grants — needs hardware/service runner. This WI
builds the harness so a granted Mac (manual or future self-hosted runner)
can execute the real end-to-end validation.

## Current surface (verified)
- `mod e2e` gated `#[cfg(all(test, any(linux, windows)))]` (main.rs:15).
  e2e.rs is written OS-agnostically (`HostComputer::detect()`, caps-skip)
  except `pointer_pos()` which has linux (xdotool) + windows
  (enigo `location()`) arms only — no macOS arm.
- On macOS the e2e tests would self-skip on thin caps; on a GRANTED Mac
  `MacComputer` legs are all present → real frames/pointer run — IF the
  module compiles there.
- `oxdive doctor` (WI-0015) probes GrantStatus {screen_recording,
  accessibility, input_monitoring}, exit 1 on missing critical; `--open`
  opens the System Settings panes.
- `OXDIVE_PROBE=1` prints caps+grants one-liner.
- `check-macos-native` CI leg: check + clippy + tests + TCC-degrade
  asserts — proves the UNGRANTED path on hosted macos-latest (SIP keeps
  TCC ungrantable there — no sudo knob, GUI-only consent).
- `packaging/macos/`: bundle.sh + Info.plist (WI-0015) — signed .app is
  the clean TCC identity (grants bind to the signing identity).
- release.yml already uses `workflow_dispatch` (dry_run precedent); no
  self-hosted runner configured anywhere.

## The TCC identity problem (load-bearing)
TCC grants bind to the RESPONSIBLE process identity, not the binary path:
- `cargo test`/`cargo run` on a dev machine → grants attach to the parent
  terminal (Terminal.app/iTerm needs Screen Recording + Accessibility +
  Input Monitoring). Works for dev validation.
- Unsigned `cargo build` binary run directly → TCC sees the binary itself;
  adhoc-signed binaries get unstable identities — prompts repeat.
- codesigned `.app` (bundle.sh + real cert, WI-0015) → stable identity,
  grants stick to the app. The harness should prefer this path when a
  cert exists, fall back to terminal-identity for dev machines.

## Options
A. Script-only: `packaging/macos/granted-check.sh` — doctor preflight +
   e2e suite via cargo test + report. Zero new code beyond pointer_pos
   macOS arm + cfg widen. Runnable anywhere with rustup.
B. A + CI dispatch: `workflow_dispatch`-only job targeting a
   `self-hosted`+`macos`+`granted` runner label — queued until Jesse
   enrolls one; harmless (dispatch-only, never auto-runs).
C. A + binary harness mode: `oxdive doctor --live` doing a real
   capture+move+ax assertion inside the shipped binary — runnable
   without cargo/rustup on the .app path. Bigger lift.
Recommendation: A+B — smallest real coverage; C defers naturally.

## Open questions for brainstorm
- pointer_pos on macOS: enigo `location()` (same API as windows arm) vs
  core-graphics `CGEventGetLocation` (dep already present for tap probe).
- Harness entry: bash script vs `cargo xtask`-style subcommand.
- Self-hosted runner: assume future label `granted-macos`; no enrollment
  performed by this WI (user ops task).
