# Decision: packaging engine — nfpm + gh-release assemble over per-OS native builds

Status: decided (WI-0015 ADR, 2026-12-16)

## Context

WI-0015's title names GoReleaser, but the deliverable is the artifact set (nfpm
deb/rpm/archlinux, PKGBUILD→AUR, signed macOS/Windows artifacts). The tool must
package binaries that are byte-identical to what `ci.yml`'s native legs verify —
a release pipeline that produces *different* binaries than the tested ones is a
verification hole.

## Findings

- `builder: rust` (GoReleaser ≥2.5) drives `cargo zigbuild` by default —
  `x86_64-pc-windows-gnu` (wrong ABI vs our MSVC-verified legs) and a zig-bundled
  macOS SDK (risk for gpui's framework/Metal surface).
- `builder: prebuilt` (import external binaries into nfpms/aurs) is
  **GoReleaser Pro only** — goreleaser#5234 closed wontfix for OSS.
- OSS GoReleaser has no per-OS split assembly — one job owns the whole release.
- cargo-dist produces shell/ps1/npm/homebrew/msi installers only; zero
  deb/rpm/archlinux/AUR support (cargo-dist#76, no plans).
- nfpm standalone (`nfpm pkg -f nfpm.yaml`) is the same engine goreleaser wraps.
- AUR publish = PKGBUILD + .SRCINFO + ssh push to `aur.archlinux.org` — ~30 lines.

## Decision

Per-OS native build jobs (`cargo build --release -p oxkite`, same deps/flags as
CI legs) → in-job signing where creds exist → an assemble job runs **nfpm** +
bundle/zip steps + `gh release` + PKGBUILD→AUR. No GoReleaser, no cargo-dist.

## Consequences

- ~150 lines of bespoke workflow owned by the repo — inspectable, no paid tier.
- Every artifact the WI names is produced; ABI parity with verified CI.
- If Jesse later buys GoReleaser Pro, the nfpm.yaml/PKGBUILD assets port verbatim.
- cargo-dist's msi/winget value stays reachable as a future polish WI.

Rejected: GoReleaser-rust (ABI divergence), GoReleaser-Pro (cost for yaml
brevity), cargo-dist (no Linux packages), hand-rolled PKGBUILD-only (no signing
orchestration).
