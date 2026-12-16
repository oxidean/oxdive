# Brainstorm — signing/notarization posture

Every real signing identity is Jesse-owned (money, accounts, identity validation).
The WI must ship working unsigned paths AND wire the signed paths behind
"if creds exist" gates so they light up the day secrets land.

## macOS

- **A — full Developer ID + notarization (RECOMMENDED when creds exist)**:
  `.app` bundle → `codesign --deep --options runtime` → `xcrun notarytool submit
  --wait` → `stapler` → `.dmg`. All on the macos runner, all scriptable.
  Creds: `APPLE_CERTIFICATE` (p12 b64) + `APPLE_CERTIFICATE_PASSWORD` +
  (`APPLE_ID`+`APPLE_APP_PASSWORD` | `APPLE_API_KEY` trio).
- **B — ad-hoc sign only**: `codesign -s -` gives a stable-ish identity so the .app
  runs and TCC behaves; Gatekeeper still warns. This is the zero-creds floor.
- v1 ships B; A activates automatically when secrets land. `Info.plist` gets
  `NSMicrophoneUsageDescription` unconditionally (cpal crashes without it).

## Windows

- **A — Azure Trusted Signing** (~$10/mo, Jesse's Azure): `signtool` +
  `Azure.CodeSigning` on the windows runner. Best price/UX ratio.
- **B — OV cert file**: `CERT_P12`+`CERT_PASSWORD` → `signtool` or `osslsigncode`.
- **C — unsigned** (floor): zip+exe + documented SmartScreen bypass; `uiAccess`
  documented as inert-unsigned. **MSIX is excluded while unsigned** — it refuses
  to install without a trusted signature.

## Linux

- Package files themselves are unsigned (normal for GitHub-Releases pkgs).
- Optional `GPG_PRIVATE_KEY` → sign `checksums.txt`; harmless if absent.

## Recommendation

One posture per artifact: macOS = B-now/A-when-creds; Windows = C-now/A-or-B-when-creds;
Linux = unsigned + optional checksum GPG. The workflow gates every signing step on
`env` presence, so Jesse adding secrets later changes no code — a pure-ops unlock.
`oxdive doctor` reports signing identity (`codesign -dv` equivalent) so users can
verify what they're running.
