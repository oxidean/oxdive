# WI-0015 — Implementation plan

## S1 — packaging assets (no compile surface)

`packaging/`:
- `icon.svg` (simple dark roundrect + dive-glyph) → `gen-icons.sh` (rsvg-convert/
  resvg + png2icns/ico via ImageMagick) → committed `icon.png` (256), `icon.icns`,
  `icon.ico`, `icon-16/32/48/128/256.png`.
- `oxdive.desktop` (Name=Oxdive, Exec=oxdive, Icon=oxdive, Categories=Utility).
- `nfpm.yaml` — formats deb/rpm/archlinux; contents: `/usr/bin/oxdive`,
  `/usr/share/applications/oxdive.desktop`, `/usr/share/icons/hicolor/256x256/apps/oxdive.png`,
  `/usr/share/licenses/oxdive/LICENSE`; maintainer/version templated.
- `PKGBUILD` (`oxdive-bin`) + `SRCINFO.template` — `source=` release tarball url,
  `package()` mirrors nfpm layout.
- `install.sh` + `install.ps1` (curl/irm fetch+unpack templates).
- `macos/Info.plist` + `macos/bundle.sh` (assemble .app; `--dry-run` skips codesign;
  sign/notarize/dmg only when `APPLE_CERTIFICATE` set, else ad-hoc + zip).
- Local validation: `nfpm` binary fetch → `nfpm pkg` on dummy payload; `plutil`-equivalent
  plist lint via python plistlib; PKGBUILD field lint via `makepkg --printsrcinfo`
  in a throwaway arch chroot if cheap, else CI.

Tests: none (assets) — CI smoke covers them (S4).

## S2 — `crates/oxdive/src/doctor.rs` (TDD)

- `trait Probe { fn grants(&self) -> Vec<GrantRow>; fn caps(&self) -> ComputerCaps;
  fn signing_identity(&self) -> String; }` — `OsProbe` binds HostComputer/WI-14
  grant probe + codesign/osslsigncode best-effort check.
- `struct Report { rows, critical_missing }`; `render(&dyn Probe) -> Report`;
  `Report::to_text()` (status icon + name + state + remediation/deep-link);
  `exit_code()` = critical_missing.is_empty().
- `--open` (macOS): `Opener` trait — `ProcessOpener` shells `open <url>`; tests
  inject a recording opener asserting URLs.
- Tests: all-ok report→exit0; missing-critical→exit1 + deep-links in text;
  soft-missing (mic) → exit0 + warn row; opener fired per missing grant only.

## S3 — wiring

- `main.rs`: `Some("doctor")` arm → `doctor::cmd(&args[1..])`.
- Bar hint (macOS): where BarState builds status lines — if probe reports
  missing critical grant, prepend "grants missing — run `oxdive doctor`".
  Probe-injected test asserting the hint appears/disappears.

## S4 — release workflow + secrets doc + CI smoke

- `.github/workflows/release.yml` per topology ADR (build matrix mirrors ci.yml
  deps; env-gated sign; assemble; gh release; publish-aur). Dry-run on
  workflow_dispatch.
- `ci.yml`: `linux` leg += `packaging smoke` (nfpm×3 + SRCINFO render + shellcheck
  on dummy payload); `check-macos-native` += `plutil -lint` + `bundle.sh --dry-run`.
- `docs/release-secrets.md` — ops checklist per ADR.

## S5 — gates

fmt/clippy/test/deny/doc sweep + windows/msvc + local nfpm smoke; commit.

## Sequencing/deps

S1/S2 independent; S3 needs S2; S4 needs S1; S5 last. One PR (init), commits per stage.
