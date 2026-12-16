# Option analysis — verification strategy

## The blocker
`xa11y-macos` build script compiles `exception_safe.m` (ObjC); `gpui` links Metal/AppKit.
No viable Linux→macOS compile: osxcross needs an Apple SDK tarball (can't fetch legally),
cargo-zigbuild can't satisfy gpui's framework/link probing (`xcrun` calls in build scripts).
**Local verification is impossible — CI is the compile host.**

## A. `macos-latest` CI leg as the merge gate (recommended)
Mirror `check-windows-native`: `cargo check` + `clippy -D warnings` + `cargo test` on
`macos-latest` (arm64, real WindowServer). Env-gated display tests run with a **TCC-aware
skip**: on CI the triple-grant is absent, so tests assert the *degrade* path
(caps-false reporting) — which is itself spec'd behavior — and skip live ax/capture asserts.

- Pros: real compiler + real WindowServer on real arm64; degrade-path verified on every
  commit; honest — no fabricated evidence.
- Cons: granted-path legs (actual SCK capture, CGEvent posts, AX tree walks) never run on
  CI — verification gap is real but bounded: leg *construction*, caps reporting, serde,
  and all platform-agnostic code is covered.

## B. Self-hosted Mac runner (Jesse's machine)
- Pros: real TCC grants possible → live-path verification.
- Cons: infra Jesse does himself per profile; runner must stay online; slow lane.
  Land it when a Mac exists — don't block WI-14 on it.

## C. `OXDIVE_PROBE`-style host probe, deferred
WI-11 verified via live `.exe` on the Windows host through WSL interop. No equivalent for
macOS — no interop bridge. The probe binary pattern still ships (compiled + tested on CI),
and a Jesse-run probe on a real Mac gives the granted-path evidence in minutes when
available. Document the command; don't gate the WI on it.

## Decision
**A + C** — `check-macos-native` CI leg is the merge gate; the probe binary ships and the
WI records "granted-path = deferred evidence, probe command documented." Scope cut per
PLAN: "least-tested leg" gets spike-grade verification, not full-grant E2E.
