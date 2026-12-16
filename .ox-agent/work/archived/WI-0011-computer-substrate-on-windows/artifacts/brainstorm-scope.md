# Brainstorm — WI-0011 scope: substrate-only vs + bar/overlay un-gating

## Option A: substrate + Windows bar/overlay parity (recommended)

Land the four substrate legs AND un-gate `run`/`bar`/overlay for Windows so
`oxdive.exe` actually works end-to-end on the host.

- Rationale: substrate alone leaves the bin `#[cfg(not(linux))]` → "not
  supported" stubs — unverifiable and un-demoable. GPUI-windows PopUp +
  Transparent paths are verified in source; the delta is mostly cfg-gate
  widening plus ~100 lines of click-through exstyle helper. WSL interop
  means runtime smoke is possible today.
- "Testable via host" is in the WI intent — a substrate that can't run its
  own probes isn't testable.

## Option B: substrate legs only

Land `computer/windows/` + caps + resolve reuse; leave main.rs/ui gates
`linux`-only.

- Rationale: smaller diff; bar/overlay parity could ride a separate WI.
- Cost: `cargo build` on Windows still yields a non-functional binary;
  probe tests can't exercise legs in-process without a window runner;
  defers the riskiest integration (GPUI windows behavior) to an unknown
  later stage.

## Option C: substrate + compile-only parity

Ungate just enough for `cargo build` (dispatch stubs), no bar/overlay.

- Cheapest "it compiles" claim; still can't smoke the legs.

## Recommendation

Option A. The substrate legs are only half the port — SkyDive parity on
Windows is the actual goal and it's within reach this WI.
