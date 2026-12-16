# WI-0027 spec — source-build `oxdive` PKGBUILD

## Contract
- `packaging/PKGBUILD.src.template`: pkgname=oxdive, pkgver=${VERSION},
  source = `oxdive-${pkgver}.tar.gz::https://github.com/oxidean/oxdive/archive/refs/tags/v${pkgver}.tar.gz`,
  sha256sums=${SHA256}; depends mirror the -bin list;
  makedepends=(cargo clang pkgconf libpipewire);
  build() `cargo build --release --locked -p oxdive` in
  `oxdive-${pkgver}`; check() `cargo test --release --locked -p oxdive`
  (hermetic; display tests ignore); package() installs
  `target/release/oxdive`, packaging/oxdive.desktop, packaging/icon.png,
  LICENSE; provides=(oxdive) conflicts=(oxdive-bin).
- `packaging/gen-pkgbuild-src.sh <version> <src-sha256> <outdir>` —
  same sed-render + .SRCINFO pattern as the -bin generator.
- release.yml: download tag tarball → sha → render dist/aur-src →
  release asset + `oxdive.git` AUR push (AUR_KEY gate, init-fallback
  clone pattern identical to -bin). **Amended 2026-12-16 (Jesse): AUR
  push deferred — asset upload only, no publish step.**
- ci.yml pkg-smoke: render + grep src PKGBUILD fields; shellcheck the
  new script if it runs shellcheck on gen scripts today.

## ACs
1. Rendered src PKGBUILD has right pkgname/source/sha256/makedepends.
2. .SRCINFO emits matching fields.
3. Release job renders + ships it; AUR push gated on AUR_KEY.
4. CI smoke exercises both generators.
5. Gates: fmt/clippy unaffected; `bash -n` on the script; CI smoke
   assertions pass locally.
