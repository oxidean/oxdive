# Brainstorm — AUR package shape

## Option A — `oxdive-bin` only (RECOMMENDED)

PKGBUILD sources the release tarball (`oxdive-<ver>-x86_64-unknown-linux-gnu.tar.gz`),
`package()` installs `/usr/bin/oxdive` + `.desktop` + icon + LICENSE. Pushed over SSH
to `aur.archlinux.org/oxdive-bin.git` from the release job when `AUR_KEY` is set;
else emitted as a release artifact for manual publish.

- Pros: standard for prebuilt rust bins; fast install; no build deps; matches what
  goreleaser `aurs:` would generate (it enforces `-bin` for binary packages too).
- Cons: doesn't build from source — some Arch purists prefer `-git`/source pkgs.

## Option B — also a source-build `oxdive` PKGBUILD

PKGBUILD runs `cargo build --release` in makepkg with `makedepends=(cargo clang
pkg-config ...)` + the full x11/wayland dep list from ci.yml.

- Pros: "proper" AUR per guidelines; users get a locally-built binary.
- Cons: ~10min compile on user machines; our dep list is heavy (gpui pulls
  fontconfig/wayland/vulkan/atspi/clang); doubles the AUR surface to maintain.
- Defer: can be added later as a second package without touching `-bin`.

## Option C — skip AUR, ship only the `archlinux` nfpm artifact

`.pkg.tar.zst` installable via `pacman -U` from the release page.

- Pros: zero AUR account dependency.
- Cons: misses the explicit "PKGBUILD→AUR" deliverable in the WI title.
- Rejected as the sole path — keep the nfpm archlinux artifact AND the AUR PKGBUILD.

**Recommendation: A** (`oxdive-bin`), with C's archlinux artifact also shipped —
they coexist: nfpm artifact for direct `pacman -U`, PKGBUILD for the AUR workflow.
Publish auth via `AUR_KEY` secret; graceful skip_upload when unset.
