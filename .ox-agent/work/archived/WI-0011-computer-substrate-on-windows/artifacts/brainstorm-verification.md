# Brainstorm — verification strategy for the Windows port

## Option A: native host build+test via WSL interop (recommended)

`powershell.exe` → `cargo.exe check|clippy|test|build` in the repo (Windows
path via `\\wsl.localhost\...` or a synced `C:\` checkout). Built
`oxdive.exe` runs on Jesse's live desktop for non-invasive probes.

- Pros: real MSVC, real link, real unit tests; the strongest signal short
  of a Windows dev box; desktop smoke possible.
- Cons: UNC paths make cargo slower (recommend a Windows-side checkout
  `C:\Users\Jesse\oxdive-build` via `robocopy` or `git clone` from the WSL
  repo as a file remote); display-gated tests touch his visible desktop —
  keep probes non-invasive; injected-input tests stay opt-in.

## Option B: `cargo-xwin` cross-check only

`cargo xwin check/clippy/test --target x86_64-pc-windows-msvc` from WSL —
test binaries can't run (no Windows), so `check`+`clippy` only.

- Pros: zero host dependence, fast.
- Cons: compile-only — no test execution, no link validation of exe.

## Option C: `windows-latest` CI as the gate

GH-hosted runner does native check/clippy/test.

- Pros: reproducible, exactly what CI does forever after.
- Cons: headless — no display/input smoke; iteration latency; can't ship
  on CI evidence alone for a desktop app.

## Recommendation

A as the ship gate + B for iteration + C added to ci.yml in this WI
(making the existing informational `check-windows` leg redundant — the
runner supersedes it; keep core-target check too as a fast-fail).
