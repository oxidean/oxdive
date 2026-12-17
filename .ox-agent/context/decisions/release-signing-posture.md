# Decision: release signing posture — env-gated per-OS, honest unsigned floors

Status: decided (WI-0015 ADR, 2026-12-16)

## Context

Real signing identities are Jesse-owned (Apple Developer Program $99/yr, Azure
Trusted Signing or OV cert, AUR SSH key, optional GPG) — none are confirmed
present. The pipeline must ship working unsigned paths now and light up signed
paths when secrets land, without code changes.

## Decision

- **macOS**: `.app` always built + `Info.plist` hardened
  (`NSMicrophoneUsageDescription` unconditional — cpal crashes without it).
  When `APPLE_CERTIFICATE` + notary creds exist: Developer ID `codesign --deep
  --options runtime` → `xcrun notarytool submit --wait` → `stapler` → `.dmg`.
  Floor: `codesign -s -` ad-hoc + documented Gatekeeper workaround.
- **Windows**: `signtool` (Azure TS `/dlib` or PFX `/f`) when `AZURE_*`/`CERT_*`
  envs exist. Floor: unsigned zip+exe + documented SmartScreen bypass. **No MSIX
  while unsigned** — MSIX refuses install without a trusted signature.
- **Linux**: packages unsigned; `checksums.txt` signed iff `GPG_PRIVATE_KEY` set.
- **AUR**: publish iff `AUR_KEY` set; else PKGBUILD emitted as release artifact.
- `oxkite doctor` reports the binary's signing identity for user verification.

## Consequences

- Release v1 is fully shippable with zero secrets; each secret is a pure-ops
  unlock flipping a single `if:` gate.
- macOS TCC grant persistence is known-flaky on ad-hoc signatures — doctor's
  checklist tells the user exactly that.
- uiAccess stays documented-but-inert until Windows signing lands.
