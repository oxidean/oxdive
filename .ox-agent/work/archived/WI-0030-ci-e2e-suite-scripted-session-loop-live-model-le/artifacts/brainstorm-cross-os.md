# Option cluster — cross-OS e2e coverage

## Linux (RECOMMENDED: full scripted e2e)
xvfb + dbus already in CI. Full scripted session: ActionBatch in, gate
review, real pointer move verified via `xdotool getmouselocation`, frame
bytes asserted in the journaled observation.

## Windows (RECOMMENDED: same suite, native leg)
`windows-latest` has a real display — the same `#[ignore]` +
`OXDIVE_TEST_DISPLAY` tests compile and run there via `cargo test -- --ignored`.

- enigo SendInput works on the runner's session-0 desktop (hosted runners
  run interactive sessions; SendInput is documented to work in CI)
- pointer assert: `GetCursorPos` via enigo itself, or powershell
- +: proves the Windows substrate end-to-end — the leg WI-0011 could only
  compile-check on dev boxes
- Risk: runner session interactivity is a Microsoft-platform detail that
  could shift; mitigate by keeping Windows e2e in the *same* ignored suite
  so a breakage is a leg failure not a suite redesign.

## macOS (keep degrade asserts — no session e2e)
Hosted runners can't grant Screen Recording/AX (TCC under SIP). The existing
`OXDIVE_TEST_DISPLAY` asserts already cover caps-false degrade — the scripted
e2e compiles under `cfg(any(linux, windows))` only.

## Wayland leg
Out of scope — xvfb is X11. Wayland e2e would need a nested compositor
(weston headless); document as follow-up if the portal leg matures.
