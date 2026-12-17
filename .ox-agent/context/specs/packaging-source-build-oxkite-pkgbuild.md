# WI-0027 spec — source-build `oxkite` PKGBUILD

## Contract
- `packaging/PKGBUILD.src.template`: pkgname=oxkite, pkgver=${VERSION},
  source = `oxkite-${pkgver}.tar.gz::https://github.com/oxidean/oxkite/archive/refs/tags/v${pkgver}.tar.gz`,
  sha256sums=${SHA256}; depends mirror the -bin list;
  makedepends=(cargo clang pkgconf libpipewire);
  build() `cargo build --release --locked -p oxkite` in
  `oxkite-${pkgver}`; check() `cargo test --release --locked -p oxkite`
  (hermetic; display tests ignore); package() installs
  `target/release/oxkite`, packaging/oxkite.desktop, packaging/icon.png,
  LICENSE; provides=(oxkite) conflicts=(oxkite-bin).
- `packaging/gen-pkgbuild-src.sh <version> <src-sha256> <outdir>` —
  same sed-render + .SRCINFO pattern as the -bin generator.
- release.yml: download tag tarball → sha → render dist/aur-src →
  release asset + `oxkite.git` AUR push (AUR_KEY gate, init-fallback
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
