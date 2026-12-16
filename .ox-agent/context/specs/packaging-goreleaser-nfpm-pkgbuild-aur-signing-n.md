---
covers:
  - packaging/**
  - .github/workflows/release.yml
  - crates/oxdive/src/main.rs
  - crates/oxdive/src/doctor.rs
  - crates/oxdive/src/ui/bar/**
  - docs/release-secrets.md
  - packaging/gen-icons.sh
---

# WI-0015 — Spec: packaging, signing, AUR, permission onboarding

## Intent

Ship installable artifacts for all three OSes (deb/rpm/archlinux + `oxdive-bin`
AUR PKGBUILD, macOS `.app`+`.dmg`, Windows zip+exe), env-gated signing where
Jesse's creds exist, a `oxdive doctor` permission checker, and a tag-driven
release pipeline whose binaries are byte-identical to what `ci.yml` verifies.

## Engine (ADR: packaging-engine)

Per-OS native `cargo build --release -p oxdive` jobs (same dep installs/flags as
`ci.yml` legs) → in-job sign where creds exist → assemble job: `nfpm` (standalone
CLI — the same engine GoReleaser wraps), bundles, `gh release`, PKGBUILD→AUR.
No GoReleaser (prebuilt import is Pro-only; `builder: rust` diverges ABI), no
cargo-dist (no Linux packages — #76).

## Contracts

1. **`packaging/` assets** — `nfpm.yaml` (formats `deb`, `rpm`, `archlinux`;
   installs `/usr/bin/oxdive`, `oxdive.desktop`, `icon.png`, `LICENSE`); icon
   set generated from committed `packaging/icon.svg` via `gen-icons.sh`
   (svg→png/icns/ico committed — no raster tool needed in CI); `PKGBUILD` for
   `oxdive-bin` sourcing the release tarball; `install.sh`/`install.ps1`
   template assets.
2. **`oxdive doctor`** — subcommand printing a per-OS grant/capability checklist:
   - macOS rows: Screen Recording, Accessibility, Input Monitoring, Microphone —
     each missing grant prints its `x-apple.systempreferences:` deep-link;
     `--open` launches the panes. Probe results come from the same `GrantStatus`/
     leg probes WI-14 added — doctor never re-implements a probe.
   - Windows/Linux rows: `ComputerCaps` + substrate notes (uiAccess-inert-unsigned
     on Windows; X11-full/Wayland-portal-consent on Linux).
   - Signing-identity line (developer-id/ad-hoc/unsigned — best-effort probe).
   - Exit 0 when all *critical* grants/caps present, 1 otherwise (critical set:
     macOS = screen recording + accessibility; windows/linux = capture+input).
   - Probe seam: `doctor::render(&dyn Probe) -> Report` — hermetic tests inject
     fake grants; the real impl binds OS probes. No OS API calls in tests.
3. **macOS `.app` bundle** — `packaging/macos/Info.plist`:
   `CFBundleIdentifier` `dev.oxidean.oxdive`, `CFBundleName` `Oxdive`,
   `NSMicrophoneUsageDescription` (unconditional — cpal crashes without it),
   `LSMinimumSystemVersion` `13.0`, `NSHighResolutionCapable` true.
   `packaging/macos/bundle.sh` assembles `Oxdive.app` from the release binary +
   plist + `icon.icns`; signing steps run only when `APPLE_CERTIFICATE` is set
   (codesign → notarytool → staple → `.dmg` via `hdiutil`); else `codesign -s -`
   ad-hoc + `.zip`. `plutil -lint` on the plist in the macOS leg.
4. **`.github/workflows/release.yml`** — `on: push tags v*` + `workflow_dispatch`
   (`dry_run` input). Jobs `build-{linux,windows,macos}` mirror `ci.yml` dep
   installs exactly and build `--release --locked`; macOS runs `bundle.sh`
   (+sign when creds); Windows runs signtool when `CERT_*`/`AZURE_*` envs set,
   else unsigned zip. `assemble` (ubuntu): nfpm deb/rpm/archlinux, tarballs,
   zip, PKGBUILD+`.SRCINFO`, `checksums.txt` (+GPG sig iff `GPG_PRIVATE_KEY`),
   `gh release create` with notes — skipped on `dry_run`. `publish-aur`: ssh
   push iff `AUR_KEY` set, else upload PKGBUILD dir as a release asset.
   **Amended 2026-12-16 (Jesse): AUR publish deferred — the publish steps and
   `AUR_KEY` are not wired; PKGBUILD+`.SRCINFO` always ship as release assets
   for a manual push.**
5. **Version sync** — release fails fast when tag `vX.Y.Z` ≠
   `cargo pkgid`-resolved `oxdive` version; one place (`cargo metadata`) is the
   source of truth.
6. **Bar status hint** — on macOS, when a *critical* grant is missing, the bar's
   status line shows "grants missing — run `oxdive doctor`" (reuses the WI-14
   probe; one line, not the deferred walkthrough card).
7. **CI snapshot verification** — the `linux` leg gains a `packaging smoke` step:
   `nfpm pkg` all three formats + `PKGBUILD` `.SRCINFO` render + `install.sh`
   shellcheck — all against a **dummy payload** (touch'd `oxdive` binary), so
   packaging is verified on every PR without a real release build.
   `check-macos-native` gains `plutil -lint` on the plist + `bundle.sh --dry-run`.
8. **`docs/release-secrets.md`** — Jesse's ops checklist: each secret name, where
   it goes (repo settings), what it unlocks, fallback behavior when absent
   (AUR account creation + SSH key, Apple Developer enrollment, Azure TS or PFX,
   optional GPG).

## Acceptance criteria

- AC1 `nfpm pkg` produces valid .deb/.rpm/.pkg.tar.zst from the dummy payload in CI.
- AC2 PKGBUILD renders `.SRCINFO` in an archlinux container leg (or `makepkg
  --printsrcinfo` inside a minimal arch chroot on ubuntu).
- AC3 `oxdive doctor` renders ≥1 row per grant/cap with correct exit codes on all
  three OSes; hermetic tests cover rendering + exit logic via injected probes.
- AC4 `doctor --open` on macOS invokes `open` with the right pane URLs (injected
  opener — never actually opens in tests).
- AC5 release.yml exists; every sign/publish step is `if:`-gated on its env;
  `dry_run` skips `gh release` + AUR push.
- AC6 `.app` assembly produces a well-formed bundle (plist lints; binary lands at
  `Contents/MacOS/oxdive`; icns present).
- AC7 Version mismatch tag↔crate fails the release with a clear error.
- AC8 Bar hint test: injected missing-critical-grant → status line contains
  `oxdive doctor`.
- AC9 All gates green on PR #1 incl. the new smoke steps.

## Out of scope (documented backlog)

Homebrew tap, winget, apt/dnf repos, source-build PKGBUILD, in-bar walkthrough
card, MSIX (until signing), auto-update. Signing identities beyond env-gated
consumption — Jesse owns enrollment.
