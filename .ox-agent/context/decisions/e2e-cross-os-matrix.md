# Decision: scripted session e2e covers linux + windows; macOS keeps degrade asserts

Status: accepted 2026-12-16 (WI-0030 brainstorming).

## Decision

The e2e module compiles under `cfg(any(target_os = "linux",
target_os = "windows"))`. Linux runs it under xvfb-run; the
`check-windows-native` job adds `OXDIVE_TEST_DISPLAY=1 cargo test --
--ignored --test-threads 1` — hosted Windows runners have interactive
desktops where SendInput works. macOS CI cannot obtain TCC grants under
SIP, so the `check-macos-native` leg keeps its existing caps-false
degrade asserts and gains no session e2e.

## Rationale

- Windows gets its first real substrate execution coverage — WI-0011
  could only compile-check on dev boxes.
- macOS honestly documents the TCC ceiling rather than faking it.

## Risks

- Hosted Windows runner interactivity is a platform detail that could
  shift; a regression is a leg failure, not a suite redesign (the suite
  stays `#[ignore]`d identically on both OSes).
