# WI-0027 ship readiness — source-build `oxdive` PKGBUILD

## What ships
- `packaging/PKGBUILD.src.template` — source-build PKGBUILD: compiles oxdive
  from the GitHub tag tarball (`cargo build --release --locked -p oxdive`),
  hermetic `check()`, installs binary + desktop + icon + LICENSE;
  `provides=oxdive`, `conflicts=oxdive-bin`.
- `packaging/gen-pkgbuild-src.sh` — sed-renderer mirroring the -bin
  generator; caller-cwd OUT resolution; emits matching `.SRCINFO`.
- `release.yml` — fetches + sha256s the tag tarball in-job, renders
  `dist/aur-src`, ships `oxdive-PKGBUILD` release asset (avoids the
  PKGBUILD/PKGBUILD collision), pushes `oxdive.git` AUR repo behind the
  existing `AUR_KEY` gate (clone-or-init fallback mirrors -bin).
- `ci.yml` — packaging smoke now exercises both generators.

## Evidence
- All 5 spec ACs verified with executed output (render + grep + shellcheck,
  re-run locally green).
- code-review `pass_with_notes` (3 non-blocking findings; the AUR
  first-push branch-pinning note is a shared pre-existing -bin pattern).
- Cargo.lock committed — `--locked` builds are sound.
- No Rust source touched: fmt/clippy/test gates unaffected (ci.yml smoke
  is the only added CI surface).

## Rollback
- Revert commit `8171e22`. The AUR `oxdive` package simply stays
  unpublished until `AUR_KEY` is configured — no live state to unwind.

## Gate
Human ship gate per workflow — IN request filed on collect.
