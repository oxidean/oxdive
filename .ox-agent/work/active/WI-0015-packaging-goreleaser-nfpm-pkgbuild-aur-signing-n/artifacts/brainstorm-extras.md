# Brainstorm — distribution extras + icon

## Homebrew tap (`brews:`-equivalent, hand-rolled)

Formula/cask into `oxidean/homebrew-tap`. Cheap (~20 lines) but: unsigned casks
still Gatekeeper-warn unless `--no-quarantine`, and it's a second publish target.
- Decision: OUT of WI-0015 scope — revisit after macOS signing exists (a signed
  .app + cask is the real value; doing it unsigned now is half-value).

## winget

Needs a signed MSIX or at least an installer-type exe + publisher identity.
- Decision: OUT — gated behind Windows signing anyway.

## Shell/powershell install scripts (cargo-dist style)

`curl | sh` fetching the tarball. Cheap to add to the release step; real value
for Linux CLI users. 
- Decision: IN — trivial addition to release assets (single static script,
  template-substituted at release). Optional-flagged; drop if it adds risk.

## Icon asset (REQUIRED — nothing exists)

Everything (.desktop, .app, MSI, AUR screenshot) needs one.
- **A — generate a minimal vector mark in-repo (RECOMMENDED)**: simple SVG
  (dive/parachute glyph on dark roundrect, matching the "skydive" motif),
  `resvg`/`rsvg-convert`/ImageMagick at release-time → 256px png + .icns + .ico.
  No design dependency; honest placeholder until real branding.
- B — commission art: wrong scope; blocks the WI on externals.

## Debian/rpm repo hosting

Real apt/dnf repos need reprepro/createrepo + hosting. GitHub-Releases-attached
.deb/.rpm files are the honest v1 (standard practice for single-binary tools).
- Decision: OUT — document `apt install ./oxdive_*.deb` flow instead.
