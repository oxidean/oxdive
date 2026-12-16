#!/usr/bin/env bash
# Render PKGBUILD.src.template + emit .SRCINFO for the source-build
# `oxdive` AUR package (source-build-pkgbuild ADR).
# Usage: gen-pkgbuild-src.sh <version-no-v> <tag-tarball-sha256> <outdir>
set -euo pipefail
VERSION="$1"; SHA256="$2"; OUT="${3:-.}"
# Resolve OUT against the CALLER's cwd before cd'ing into packaging/.
mkdir -p "$OUT" && OUT="$(cd "$OUT" && pwd)"
cd "$(dirname "$0")"

# sed not envsubst — gettext isn't guaranteed on macOS runners.
sed -e "s/\${VERSION}/$VERSION/g" -e "s/\${SHA256}/$SHA256/g" \
  PKGBUILD.src.template > "$OUT/PKGBUILD"

cat > "$OUT/.SRCINFO" <<EOF
pkgbase = oxdive
	pkgdesc = Cross-platform computer-use agent — hotkey-summoned floating bar driving AI providers over your real screen
	pkgver = ${VERSION}
	pkgrel = 1
	url = https://github.com/oxidean/oxdive
	arch = x86_64
	license = Apache-2.0
	depends = fontconfig
	depends = libxcb
	depends = libxkbcommon
	depends = wayland
	depends = dbus
	depends = at-spi2-core
	depends = alsa-lib
	depends = libglvnd
	makedepends = cargo
	makedepends = clang
	makedepends = pkgconf
	makedepends = libpipewire
	provides = oxdive
	conflicts = oxdive-bin
	source = oxdive-${VERSION}.tar.gz::https://github.com/oxidean/oxdive/archive/refs/tags/v${VERSION}.tar.gz
	sha256sums = ${SHA256}

pkgname = oxdive
EOF

echo "rendered $OUT/PKGBUILD + $OUT/.SRCINFO (v${VERSION}, source-build)"
