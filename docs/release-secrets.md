# Release secrets — ops checklist

`release.yml` ships a complete unsigned release with zero secrets. Each secret
below is a pure-ops unlock: add it under **Settings → Secrets and variables →
Actions** and the corresponding step lights up on the next tag — no code change.

| Secret | Unlocks | How to obtain | Fallback when absent |
|---|---|---|---|
| `APPLE_CERTIFICATE` | Developer ID signing of `Oxdive.app` | Apple Developer Program ($99/yr) → Xcode → Developer ID Application cert → export .p12 → `base64 -i cert.p12` | ad-hoc `codesign -s -`; `.zip` instead of `.dmg`; Gatekeeper warns (right-click→Open) |
| `APPLE_CERTIFICATE_PASSWORD` | p12 import password | chosen at export | — |
| `APPLE_ID` | `notarytool` submission | the Apple ID on the developer account | no notarization |
| `APPLE_APP_PASSWORD` | `notarytool` auth | appleid.apple.com → app-specific password | — |
| `APPLE_TEAM_ID` | notary submission scoping | developer.apple.com → Membership → Team ID | — |
| `WINDOWS_CERT_PFX` | Authenticode `signtool` on `oxdive.exe` | OV/EV cert → export .pfx → base64 | unsigned exe; SmartScreen "More info → Run anyway" |
| `WINDOWS_CERT_PASSWORD` | pfx password | chosen at export | — |
| `AUR_KEY` | publish `oxdive-bin` PKGBUILD to AUR | AUR account (aur.archlinux.org) → register a dedicated SSH *public* key → private key (no passphrase) into this secret | PKGBUILD+.SRCINFO shipped as release assets for manual `git push` to `ssh://aur@aur.archlinux.org/oxdive-bin.git` |
| `GPG_PRIVATE_KEY` (optional) | `checksums.txt.asc` detached signature | `gpg --export-secret-keys -a <keyid>` | checksums unsigned |

## Notes

- **Azure Trusted Signing** is the recommended Windows path (~$10/mo, no USB
  token) but needs Jesse's Azure tenant + identity validation + a
  `metadata.json`; wire it via the official `Azure/trusted-signing-action` when
  the account exists — the PFX branch works today.
- **MSIX** stays excluded while unsigned — it refuses to install without a
  trusted signature.
- The AUR package is `oxdive-bin` (binary repackage). A source-build `oxdive`
  PKGBUILD is a documented backlog item.
- First release: after PR #1 merges, tag `v0.1.0` on the merge commit —
  `version-check` fails the pipeline if `Cargo.toml` disagrees.
