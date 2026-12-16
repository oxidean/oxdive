#!/usr/bin/env bash
# Render PKGBUILD.template + emit .SRCINFO for AUR publish.
# Usage: gen-pkgbuild.sh <version-no-v> <tarball-sha256> <outdir>
set -euo pipefail
VERSION="$1"; SHA256="$2"; OUT="${3:-.}"
# Resolve OUT against the CALLER's cwd before cd'ing into packaging/.
mkdir -p "$OUT" && OUT="$(cd "$OUT" && pwd)"
cd "$(dirname "$0")"

# sed not envsubst — gettext isn't guaranteed on macOS runners.
sed -e "s/\${VERSION}/$VERSION/g" -e "s/\${SHA256}/$SHA256/g" \
  PKGBUILD.template > "$OUT/PKGBUILD"

cat > "$OUT/.SRCINFO" <<EOF
pkgbase = oxdive-bin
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
	provides = oxdive
	conflicts = oxdive
	source = oxdive-${VERSION}-x86_64-unknown-linux-gnu.tar.gz::https://github.com/oxidean/oxdive/releases/download/v${VERSION}/oxdive-${VERSION}-x86_64-unknown-linux-gnu.tar.gz
	sha256sums = ${SHA256}

pkgname = oxdive-bin
EOF

echo "rendered $OUT/PKGBUILD + $OUT/.SRCINFO (v${VERSION})"
