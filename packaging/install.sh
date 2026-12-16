#!/usr/bin/env bash
# Oxdive installer — fetches the release tarball for your platform and
# installs the binary + desktop entry. Usage:
#   curl -fsSL https://github.com/oxidean/oxdive/releases/latest/download/install.sh | sh
set -euo pipefail

REPO="oxidean/oxdive"
VER="${OXDIVE_VERSION:-latest}"

case "$(uname -sm)" in
  "Linux x86_64") T="x86_64-unknown-linux-gnu" ;;
  "Linux aarch64") T="aarch64-unknown-linux-gnu" ;;
  *) echo "unsupported: $(uname -sm) (macOS: use the .dmg; Windows: install.ps1)" >&2; exit 1 ;;
esac

# Assets are versioned — resolve the latest tag to build a real URL.
if [ "$VER" = latest ]; then
  TAG="$(curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" \
    | sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p')"
  [ -n "$TAG" ] || { echo "could not resolve latest release tag" >&2; exit 1; }
  VER="${TAG#v}"
fi
URL="https://github.com/${REPO}/releases/download/v${VER}/oxdive-${VER}-${T}.tar.gz"

TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
echo "downloading $URL"
curl -fsSL "$URL" -o "$TMP/oxdive.tar.gz"
tar -xzf "$TMP/oxdive.tar.gz" -C "$TMP"

PREFIX="${OXDIVE_PREFIX:-$HOME/.local}"
install -Dm755 "$TMP/oxdive" "$PREFIX/bin/oxdive"
if [ -f "$TMP/oxdive.desktop" ]; then
  install -Dm644 "$TMP/oxdive.desktop" "$PREFIX/share/applications/oxdive.desktop" 2>/dev/null || true
  install -Dm644 "$TMP/icon.png" "$PREFIX/share/icons/hicolor/256x256/apps/oxdive.png" 2>/dev/null || true
fi
echo "installed $PREFIX/bin/oxdive — launch it, or run 'oxdive doctor' to check permissions"
