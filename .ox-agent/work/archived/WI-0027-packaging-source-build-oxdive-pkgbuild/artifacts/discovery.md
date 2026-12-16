# WI-0027 discovery — source-build `oxdive` PKGBUILD

## Context
WI-0015's aur-package-shape ADR shipped `oxdive-bin` (binary repackage)
and deferred this: the source-build `oxdive` PKGBUILD. Existing
machinery: `packaging/PKGBUILD.template` + `gen-pkgbuild.sh` (sed-render
+ .SRCINFO emit), release.yml render+publish+AUR-push steps, ci.yml
pkg-smoke.

## What the source build needs
`cargo tree` on the DEFAULT build already resolves `bindgen` +
`pipewire-sys` (xcap's wayland path) — makedepends must carry
`cargo`, `clang` (libclang for bindgen), `pkgconf`, `libpipewire`
(headers; Arch doesn't split -dev). Runtime `depends` mirror the
-bin list (`libpipewire` dlopen'd — optional at runtime, headers
needed at build). whisper-rs stays behind `voice-local` — NOT in
the default package.

## Shape
- `PKGBUILD.src.template`: pkgname=oxdive, source = GitHub auto tag
  tarball (`archive/refs/tags/v${pkgver}.tar.gz` — exists once the
  release tag lands), `build()` = `cargo build --release --locked
  -p oxdive`, `check()` = hermetic `cargo test` (display tests are
  ignored), `package()` installs binary/desktop/icon/LICENSE from
  `packaging/`. provides=(oxdive), conflicts=(oxdive-bin).
- `gen-pkgbuild-src.sh` — same sed-render + .SRCINFO pattern; takes
  the tag-tarball sha256 (release job downloads it post-tag).
- release.yml: second render + asset + optional `oxdive.git` AUR
  push behind the same AUR_KEY gate.
- ci.yml pkg-smoke: render + grep both templates.

## Seams/risks
- Tag-tarball sha must be fetched at release time (can't precompute).
- `cargo build --release` on a real Arch box is the heavy path —
  `check()` runs the hermetic suite so broken-env builds fail early.
