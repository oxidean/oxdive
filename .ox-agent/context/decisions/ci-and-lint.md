# Decision: CI matrix and lint bar

Status: accepted 2026-12-15 (WI-0001 brainstorming).
Analysis: `work/active/WI-0001-*/artifacts/brainstorm-ci-lint.md`.

## Decision

- **CI** (`.github/workflows/ci.yml`): one full `ubuntu-latest` leg —
  `fmt --check`, `clippy --all-targets -- -D warnings`, `cargo test
  --workspace`, `cargo deny check`, `cargo build`. Plus compile-only
  `cargo check --target` legs for `x86_64-pc-windows-msvc` and
  `aarch64-apple-darwin` **if resolvable without SDK pain** — they exist
  to keep target-gated deps resolving, not to claim OS support.
  `kunobi-ninja/kache-action@v1` for cache; sysdeps per tech-stack.md +
  `clang` (libspa-sys bindgen).
- **Lint bar:** default rustfmt; clippy `-D warnings` (pedantic/nursery
  NOT enabled pre-1.0); `#![warn(missing_docs)]` on `oxdive-core` only;
  `cargo deny` bans copyleft + advisories, duplicate-version warnings
  allowed-warn initially (GPUI dupes).
- **Toolchain:** `stable` only via rust-toolchain.toml (GPUI tracks it);
  no MSRV claim — recorded as "latest stable".
- The workflow matrix is written extensible: WI-0011/WI-0014 add real
  windows/macos runner legs when their substrates exist.

## Rationale

- Honest gating: nothing claims Windows/macOS works before substrates
  land; check-legs prevent cfg-dep bit-rot meanwhile.
- Ubuntu runner (not Arch container): cargo-dist/nfpm packaging paths in
  WI-0015 target deb ecosystems first; Arch coverage comes from the
  PKGBUILD lane + dev box.
- `-D warnings` without pedantic: keeps signal high while GPUI churn
  makes pedantic-class lints tax rather than value.

## Rejected alternatives

- Full 3-OS runner matrix now — burns runner minutes on nonexistent
  substrates; macOS TCC paths can't run in CI anyway.
- Arch container primary — faithful to dev env but doubles packaging-lane
  divergence for the deb-targeting WI-0015.

## Risks accepted

- `aarch64-apple-darwin` check leg may prove unfeasible from Linux CI
  (SDK requirements) — if so, drop it and rely on WI-0014's real runner.
- `cargo deny` warn-on-dupes can hide real dup problems; tighten to deny
  at first release.
