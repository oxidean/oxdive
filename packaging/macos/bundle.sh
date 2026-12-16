#!/usr/bin/env bash
# Assemble Oxdive.app from a release binary.
# Usage: bundle.sh <path-to-oxdive-binary> <version> [--dry-run]
#   --dry-run: assemble only — no codesign, no dmg (CI smoke).
# Signing/notarize run only when APPLE_CERTIFICATE + notary creds are set;
# else ad-hoc codesign + .zip output.
# Intermediates live OUTSIDE dist/ — only the final artifact lands there so
# `upload-artifact path: dist/*` can't pick up unstapled/incomplete output.
set -euo pipefail
cd "$(dirname "$0")/../.."

BIN="$1"; VERSION="$2"; DRY="${3:-}"
APP="build/Oxdive.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" dist

install -m755 "$BIN" "$APP/Contents/MacOS/oxdive"
sed "s/\${VERSION}/$VERSION/g" packaging/macos/Info.plist > "$APP/Contents/Info.plist"
install -m644 packaging/icon.icns "$APP/Contents/Resources/icon.icns"

echo "assembled $APP"

if [ "$DRY" = "--dry-run" ]; then
  echo "dry-run — skipping codesign/notarize/dmg"
  exit 0
fi

if [ -n "${APPLE_CERTIFICATE:-}" ] && [ -n "${APPLE_ID:-}" ] && \
   [ -n "${APPLE_APP_PASSWORD:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ]; then
  # Cert + keychain cleanup on ANY exit — a failed codesign/notarytool must
  # not leave the raw p12 or the imported identity on the runner.
  trap 'rm -f /tmp/oxdive-cert.p12 /tmp/Oxdive-submit.zip; security delete-keychain ci.keychain >/dev/null 2>&1 || true' EXIT
  echo "$APPLE_CERTIFICATE" | base64 -d > /tmp/oxdive-cert.p12
  security create-keychain -p ci ci.keychain
  security default-keychain -s ci.keychain
  security unlock-keychain -p ci ci.keychain
  security import /tmp/oxdive-cert.p12 -k ci.keychain -P "$APPLE_CERTIFICATE_PASSWORD" -T /usr/bin/codesign
  security set-key-partition-list -S apple-tool:,apple: -s -k ci ci.keychain
  codesign --deep --force --options runtime --sign "Developer ID Application" "$APP"
  codesign --verify --deep --strict "$APP"
  ditto -c -k --keepParent "$APP" /tmp/Oxdive-submit.zip
  xcrun notarytool submit /tmp/Oxdive-submit.zip --apple-id "$APPLE_ID" --password "$APPLE_APP_PASSWORD" --team-id "$APPLE_TEAM_ID" --wait
  rm -f /tmp/Oxdive-submit.zip
  xcrun stapler staple "$APP"
  # .dmg for distribution — the only artifact that reaches dist/.
  hdiutil create -volname Oxdive -srcfolder "$APP" -ov -format UDZO "dist/Oxdive-${VERSION}-aarch64-apple-darwin.dmg"
  echo "signed + notarized + stapled → dist/Oxdive-${VERSION}-aarch64-apple-darwin.dmg"
else
  codesign --force --deep -s - "$APP" || true
  ditto -c -k --keepParent "$APP" "dist/Oxdive-${VERSION}-aarch64-apple-darwin.zip"
  echo "ad-hoc signed (no APPLE_CERTIFICATE) → dist/Oxdive-${VERSION}-aarch64-apple-darwin.zip"
fi
