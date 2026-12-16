# WI-0015 — Discovery digest

Intent (PLAN.md WI-15): `cargo-dist` installers + `nfpm` deb/rpm/**archlinux** + **PKGBUILD→AUR**,
signing, notarize, TCC walkthrough. WI title: "GoReleaser nfpm+PKGBUILD/AUR, signing, notarize,
permission onboarding". Deps (per-OS WIs) all shipped: WI-2 linux, WI-11 windows, WI-14 macOS —
validated green on PR #1 CI legs (`linux`, `check-windows-native`, `check-macos-native`).

## Current repo surface

- No packaging/release config of any kind — clean slate (no `.goreleaser.yaml`, `dist-workspace.toml`,
  nfpm, PKGBUILD, CI release job).
- Binary: `oxdive` v0.1.0, `crates/oxdive` bin crate in a 2-crate workspace; description + Apache-2.0
  license + repository already in `[workspace.package]`/`[package]` — packager metadata mostly free.
- `ci.yml` has four legs: `linux` (ubuntu, full gate incl. xvfb display tests), `check-windows`
  (xwin cross-check), `check-windows-native`, `check-macos-native` — release builds must reuse the
  same per-OS build flags to not diverge from what's verified.
- Reusable for onboarding UX: `GrantStatus` probe + `OXDIVE_PROBE` output (WI-14) already enumerate
  macOS grants; `ComputerCaps` reports leg presence on every OS.
- No icon asset anywhere — .desktop file, .app bundle, MSI all need one (must be produced).
- enigo on linux = x11rb backend (XTest), Wayland input via portal RemoteDesktop — **no
  `/dev/uinput`, no `input` group, no udev rules needed** → nfpm needs no postinstall privilege
  scripts. Portal consent is runtime, per-request.

## Tool-landscape findings (Dec 2026)

- **GoReleaser** (`builder: rust` since v2.5) drives `cargo zigbuild` (default) / `cross` / `cargo`.
  `nfpms:` formats include `deb`, `rpm`, `apk`, `archlinux`, `msix`. `aurs:` publishes a binary
  `-bin` PKGBUILD; `aur_sources:` publishes a source-build PKGBUILD. Exactly the WI's title shape.
- **BLOCKER: `builder: prebuilt` is GoReleaser Pro only** (goreleaser#5234 — maintainer confirmed
  won't-add to OSS). OSS cannot import externally-built binaries into `nfpms`/`aurs`.
- `builder: rust` default `cargo zigbuild` produces `*-windows-gnu` (wrong ABI vs the MSVC-verified
  legs) and darwin targets through zig's bundled SDK — high risk for gpui's framework/Metal surface,
  and the shipped binaries would differ from every verified CI build. Not acceptable.
- OSS GoReleaser runs the whole pipeline in one job on one OS — no per-OS split assembly (Pro-only).
- **cargo-dist**: installers = shell, powershell, npm, homebrew, msi. **No deb/rpm/archlinux/AUR**
  (cargo-dist#76 open since 2023, "no immediate plans"). macOS dmg/.app and winget are listed
  future-installers only.
- **nfpm standalone** (`nfpm pkg -f nfpm.yaml`) does deb/rpm/archlinux/apk/msix from one config —
  the same engine GoReleaser wraps, usable without it.
- AUR publish is thin: PKGBUILD + `.SRCINFO` + `ssh://aur@aur.archlinux.org/<pkg>.git` — a ~30-line
  step (aurpublish-style) or goreleaser `aurs:` in Pro.
- Windows **MSIX requires signing to install** (self-signed needs cert pre-import — bad UX) →
  unsigned-Windows v1 should ship zip+exe; MSIX only once real signing exists.
- macOS: unsigned download = Gatekeeper block (right-click→Open workaround); TCC grant persistence
  is flaky on ad-hoc-signed binaries. Proper path = Developer ID cert + `codesign` +
  `xcrun notarytool` + `stapler`, all scriptable on the macos runner.
- Windows signing paths: Azure Trusted Signing (~$10/mo, needs Jesse's Azure + identity validation),
  OV/EV cert ($100-300/yr, `signtool`/osslsigncode), or deferred → SmartScreen warning documented.
- `uiAccess` manifest (input to elevated windows) only takes effect when Authenticode-signed AND
  installed under Program Files — moot until Windows signing exists.

## Signing/infra dependencies owned by Jesse (human inputs the pipeline can't produce)

- **Apple Developer Program** membership ($99/yr) → Developer ID cert + notary creds
  (`APPLE_CERTIFICATE` p12-b64, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_ID`+`APPLE_APP_PASSWORD` or
  API key trio). Absent → ad-hoc-sign + document Gatekeeper workaround.
- **AUR account** + dedicated SSH keypair (`AUR_KEY` secret) for `oxdive-bin`. Absent → generate
  PKGBUILD as release artifact (`skip_upload` semantics), Jesse publishes manually.
- **Windows cert/Azure Trusted Signing** — absent → unsigned zip+exe.
- Optional: release-signing GPG key for checksums.

## Release workflow shape (fits existing CI)

Tag `v*` → three native build jobs (ubuntu/windows/macos) running `cargo build --release -p
oxdive` with the same dep installs as `ci.yml` legs → in-job sign where possible (macos
codesign+notarytool, windows signtool-if-cert) → assemble job: nfpm (deb/rpm/archlinux), tarballs,
.app bundle+dmg, zip+exe, `.desktop`+icon+LICENSE bundled → `gh release` → PKGBUILD→AUR step.
Release dry-runs must be CI-able on PRs (snapshot mode, no publish).

## Onboarding UX half

- `oxdive doctor`/`permissions` subcommand: probe + print per-OS grant state (reuses `GrantStatus`,
  `OXDIVE_PROBE`, `ComputerCaps`), exit code reflects readiness.
- macOS walkthrough: per-grant row (Screen Recording / Accessibility / Input Monitoring /
  Microphone) → deep-link `x-apple.systempreferences:` pane + re-probe loop. In-bar first-run
  checklist is the natural home; CLI alone is the minimal slice.
- Windows/Linux: doctor prints capability notes (uiAccess/elevation caveat; Wayland portal-consent
  notes) — no prompts needed at install.

## Open decisions for brainstorm

1. Packaging engine: OSS-GoReleaser-builds vs **nfpm+gh-release assemble** vs cargo-dist(+nfpm bolt-on) vs GoReleaser-Pro-prebuilt.
2. AUR package: `-bin` only vs also source-build (`aur_sources` equivalent — hand-written PKGBUILD).
3. Signing posture per OS now vs deferred (all four Jesse-owned deps unknown).
4. Onboarding UX scope: CLI doctor only vs also in-bar macOS walkthrough.
5. Distribution extras: homebrew tap? winget? (both trivial later; scope guard for WI-0015).
6. Icon/branding: needs *some* asset — generate minimal SVG→png/icns/ico in-repo.
