# Decision: `macos-latest` CI leg is the merge gate; granted-path probe deferred

Status: accepted 2026-12-16 (WI-0014 brainstorming).

## Decision

Add `check-macos-native` to CI mirroring `check-windows-native`:
`cargo check` + `cargo clippy -- -D warnings` + `cargo test` on
`macos-latest` (arm64, WindowServer). Env-gated display tests run
TCC-aware: ungranted grants → assert the caps-false degrade path
(spec'd behavior) and skip live ax/capture/input asserts. The
`OXKITE_PROBE` binary ships compiled; a Jesse-run probe on a real Mac
yields granted-path evidence in minutes — documented, not gated.

## Rationale

- No viable Linux→macOS compile (`xa11y-macos` ObjC shim + gpui
  Metal/AppKit/`xcrun` probing); CI is the only compile host.
- The degrade path is spec'd behavior and *is* CI-verifiable — honest
  coverage instead of fabricated evidence.

## Rejected

- Self-hosted Mac runner — infra Jesse owns; lands when a Mac exists.
- Gate on granted-path E2E — no Mac CI grant path exists under SIP.

## Risks

- Live-path legs (real SCK capture, CGEvent posts, AX walks) unverified
  until a granted run — bounded to legs; all shared code is tested.
