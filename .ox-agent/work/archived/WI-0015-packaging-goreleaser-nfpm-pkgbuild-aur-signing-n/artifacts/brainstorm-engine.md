# Brainstorm — packaging engine

The core fork: who builds the binaries vs who packages them, given that OSS GoReleaser
cannot import prebuilt binaries (Pro-only) and `builder: rust` uses zigbuild/cross.

## Option A — nfpm + gh-release assemble (RECOMMENDED)

Per-OS native runner jobs build `cargo build --release -p oxdive` with the exact dep
installs + flags of the `ci.yml` legs, sign in-job where creds exist, upload artifacts.
An assemble job (ubuntu) runs `nfpm pkg` for deb/rpm/archlinux, builds the .app+dmg
(from the signed macOS binary), zips the Windows exe, then `gh release create` +
a PKGBUILD→AUR step.

- Pros: binaries are bit-identical to what CI verifies; every step inspectable;
  fully OSS; AUR/nfpm semantics identical to what goreleaser would emit (nfpm IS
  goreleaser's engine); dry-run on PRs via `nfpm pkg` + `gh release` skipped.
- Cons: ~150 lines of bespoke workflow + PKGBUILD template we own; no single
  `goreleaser release` command; release config is ours to maintain.
- Risk: low — each piece (nfpm, hdiutil, gh release, ssh+git for AUR) is commodity.

## Option B — OSS GoReleaser `builder: rust` end-to-end

One job per OS runs goreleaser with `tool: cargo` (not zigbuild) + per-OS `targets:`.

- Fatal flaw: OSS has no split-assembly — each run wants to own the whole release.
  Multi-job partial releases race on the shared `release:` object; and on ubuntu
  the rust builder still can't produce darwin/windows-msvc binaries (zigbuild only,
  or cargo without the SDK/MSVC). Workable only with ugly per-OS goreleaser configs
  + racy release uploads.
- REJECTED on mechanics, not taste.

## Option C — cargo-dist for installers + nfpm for Linux pkgs

cargo-dist generates polished release CI + shell/ps1/homebrew/msi installers; bolt
nfpm on for deb/rpm/archlinux and hand-roll AUR.

- Pros: dist's generated CI is very good; msi installer is real value for Windows.
- Cons: two tools for the same job; dist's own CI file wants to own release flow and
  conflicts with our assemble step; still no AUR — the bespoke parts don't shrink.
- Deferred: revisit `msi` + winget as a later polish WI if Windows UX demands it.

## Option D — GoReleaser Pro (prebuilt builder)

Pay for Pro, get `builder: prebuilt` + `aurs:` in one yaml.

- Pros: single config file; `aurs:`/`nfpms:`/`signs:` are one-line each.
- Cons: ~$290/yr recurring for config sugar; pipeline still needs the same per-OS
  build+sign jobs; locks release mechanics behind a paid binary in CI.
- Rejected unless Jesse prefers buying the yaml brevity.

**Recommendation: A.** The WI title says "GoReleaser nfpm+PKGBUILD/AUR" — the intent is
the artifacts (nfpm packages, PKGBUILD in AUR), not the brand; Option A delivers all
of them with OSS tools and zero ABI divergence from verified CI.
