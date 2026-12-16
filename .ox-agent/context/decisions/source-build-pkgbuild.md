# Decision: source-build `oxdive` AUR package alongside `oxdive-bin`

Status: accepted 2026-12-16 (WI-0027; completes `aur-package-shape` —
its deferral lands).

## Decision

- `PKGBUILD.src.template` + `gen-pkgbuild-src.sh` — parallel to the
  -bin machinery; `pkgname=oxdive`, `provides/conflicts` mirrored.
- Source = GitHub auto tag tarball `archive/refs/tags/v${pkgver}`,
  sha fetched in the release job (generated when the tag lands).
- `build()`: `cargo build --release --locked -p oxdive`;
  `check()`: the hermetic test suite (display tests self-ignore).
- `makedepends`: `cargo` `clang` `pkgconf` `libpipewire` — the default
  dep tree already pulls bindgen + pipewire-sys via xcap.
- Release: second render + asset + `oxdive.git` AUR push behind the
  same `AUR_KEY` gate; `voice-local` stays opt-in (not packaged).

## Rejected alternatives

- Mode-flag in one template — two genuinely different PKGBUILDs.
- Asset-only (no AUR push) — same cost, half the delivery.

## Risks accepted

- Source-build users pay full compile time (~gpui); that's the
  documented point of a -bin/source split.
