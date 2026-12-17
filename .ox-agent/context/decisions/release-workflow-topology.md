# Decision: release workflow topology — tag → native matrix → assemble → publish

Status: decided (WI-0015 ADR, 2026-12-16)

## Context

Release must build what CI verifies, sign where creds exist, and publish to
GitHub Releases + AUR — while remaining dry-runnable on PRs.

## Decision

`.github/workflows/release.yml` triggered on `v*` tags (and `workflow_dispatch`
with a dry-run flag):

1. **build-{linux,windows,macos}** — same system-dep installs as `ci.yml` legs,
   `cargo build --release -p oxkite` (same profile; `--locked` against
   Cargo.lock). macOS job additionally bundles `.app`, signs, notarizes,
   packages `.dmg`. Windows job signs when creds exist. Each uploads named
   artifacts.
2. **assemble** (ubuntu) — downloads all; `nfpm pkg` → deb/rpm/archlinux;
   tarballs (linux x86_64 + aarch64 if built); zip for windows; `.SRCINFO` +
   PKGBUILD; `checksums.txt` (+GPG sig iff key); static install.sh/ps1
   template-substituted; `gh release create` with generated notes.
3. **publish-aur** — `ssh` push of PKGBUILD+.SRCINFO to `oxkite-bin` when
   `AUR_KEY` present; else artifact-only.

PR-triggered snapshot runs stop after assemble (no release, no AUR) so the whole
pipeline stays CI-verified.

## Consequences

- First real release = tag on the init-PR merge commit (v0.1.0).
- Adding a second arch/OS = +1 matrix entry + nfpm `platforms` line.
- Rollback: delete tag + `gh release delete`; AUR pkgs are versioned (no
  un-publish problem — old PKGBUILD stays valid).
