# Brainstorm: CI + lint bar

Repo has zero CI today. Linux-first product; win/mac substrates don't
exist until WI-11/WI-14 but their deps are already declared (target-gated).

## CI matrix

**A: linux runner + per-OS compile gates (recommended)**
- One `ubuntu-latest` (or Arch container — matches dev box) job: fmt,
  clippy, test, `cargo deny`, `cargo check`.
- `cargo check --target x86_64-pc-windows-msvc` and
  `aarch64-apple-darwin` as *compile-only* legs so target-gated deps keep
  resolving — no tests run there, no substrate exists there yet.
- `kunobi-ninja/kache-action@v1` for the build cache (decided stack);
  runner images install the sysdeps from tech-stack.md + `clang`.
+ Cheap, honest: nothing claims Windows/macOS works before it exists;
  keeps cfg-locked deps from bit-rotting.
− Cross-compile checks for apple-darwin from Linux are genuinely painful
  (osxcross or nothing) — if `cargo check --target` on macOS can't resolve
  without SDK pieces, drop it to a `windows` leg only + a comment.

**B: full 3-OS runner matrix now**
+ Real toolchains per OS.
− macOS/Windows runner minutes burn on a substrate that doesn't exist;
  TCC-gated APIs can't be exercised in CI anyway; revisits per-OS at
  WI-11/WI-14 is the honest schedule. Rejected as premature — keep the
  workflow file's matrix *extensible* so the OS WIs add a runner leg.

## Lint bar (recommended set)

- `cargo fmt --check` — default rustfmt (no unstable options; stable toolchain).
- `cargo clippy --all-targets --all-features -- -D warnings` —
  pedantic NOT enabled (pre-1.0 codebase, GPUI API churn; pedantic lint
  fights are tax not signal). Revisit at first release.
- `cargo test --workspace`.
- `cargo deny check` — bans copyleft (Apache-2.0 project), advisories,
  duplicate-version warnings as warnings-not-errors initially (GPUI pulls
  dupes; tighten later).
- `#![warn(missing_docs)]` on `oxdive-core` only — the contract crate
  earns docs; the bin crate doesn't need the ceremony yet.
- `.gitattributes`-level: `*.rs text eol=lf`; `.editorconfig` optional.

## Open questions for specify

- Runner image: `ubuntu-latest` + apt deps (documented equivalents exist)
  vs `archlinux` container + pacman (matches dev env exactly). Ubuntu is
  the safer default for `cargo-dist`/nfpm packaging later — recommend
  ubuntu + a commented pacman alternative.
- Nightly fmt/clippy? No — `stable` only (rust-toolchain.toml already).
- MSRV: none declared yet; `stable` pin means "latest stable". Record it.
