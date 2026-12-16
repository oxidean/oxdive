# Decision: AUR package — `oxdive-bin` PKGBUILD + standalone archlinux artifact

Status: decided (WI-0015 ADR, 2026-12-16)

## Context

PLAN.md/WI-15 demands PKGBUILD→AUR. Two AUR conventions: `-bin` (repackages the
release binary) vs source-build (compiles in makepkg).

## Decision

- `oxdive-bin` PKGBUILD: `source=` the release tarball for
  `x86_64-unknown-linux-gnu`, `package()` installs `/usr/bin/oxdive`,
  `oxdive.desktop`, icon, LICENSE. Published via SSH to
  `aur.archlinux.org/oxdive-bin.git` when `AUR_KEY` exists; else shipped as a
  release asset for manual publish.
- The nfpm `archlinux` `.pkg.tar.zst` artifact is also released for direct
  `pacman -U` — independent of AUR availability.
- Source-build `oxdive` PKGBUILD deferred (compile-time + dep-list weight on
  user machines vs. marginal purist value).

## Consequences

- AUR account + SSH key registration is Jesse's one manual step; everything else
  is automated. When absent the deliverable still exists as an artifact.
- `.SRCINFO` is generated in the release job (`makepkg --printsrcinfo` in a
  minimal arch container or via the known-fields template).
