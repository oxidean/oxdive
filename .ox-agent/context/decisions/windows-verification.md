# Decision: native host build via WSL interop is the Windows ship gate

Status: accepted 2026-12-15 (WI-0011 brainstorming).

## Decision

Verification ladder for Windows code:

1. **Iteration:** `cargo xwin check|clippy|test --no-run
   --target x86_64-pc-windows-msvc` from WSL (cargo-xwin 0.25.0).
2. **Gate:** native `cargo.exe check|clippy|test|build` on the Windows
   host via `powershell.exe` interop — rustup `stable-x86_64-pc-windows-msvc`
   installed via winget. Build dir: a Windows-side checkout
   (`C:\Users\Jesse\oxdive-build`, synced via `robocopy` or a file-remote
   clone) because `\\wsl.localhost` UNC paths make cargo slow and can
   break build scripts.
3. **Smoke:** non-invasive runtime probes (`overlay-probe`, `bar-probe`,
   `mcp-serve` handshake) may run on the live desktop; input-injection
   tests stay behind a separate opt-in env flag and are not part of the
   default gate.
4. **CI:** add a `windows-latest` job (native check/clippy/unit tests;
   display-gated tests skip headless). The existing informational
   `check-windows` cross-check leg stays as a fast-fail for
   `oxdive-core`.

## Rationale

- Real MSVC link + real test execution beats compile-only cross-checks;
  WSL interop makes it free.
- CI runners are headless — they verify compilation forever-after, not
  the interactive behavior only a desktop session shows.

## Rejected alternatives

- xwin-only — no test execution, no exe link validation.
- CI-only — headless runners can't exercise the desktop surfaces this
  WI exists to ship.

## Risks

- Running the agent's own input injection on a live desktop is invasive —
  gated behind a second env flag; default probes never move the user's
  cursor.
