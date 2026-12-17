# WI-0031 implementation plan

## S1 — mechanical rename (contracts 1-3)
- `git mv crates/oxdive crates/oxkite`, `git mv crates/oxdive-core
  crates/oxkite-core`, `git mv packaging/oxdive.desktop
  packaging/oxkite.desktop`, `git mv dist/Oxdive.app dist/Oxkite.app`.
- Case-variant sed sweep over live tree (exclusions per spec contract 1):
  `oxdive`→`oxkite`, `OXDIVE`→`OXKITE`, `Oxdive`→`Oxkite`, `OxDive`→`oxkite`.
- Cargo.toml name/lib/bin/workspace fields; `cargo check` regenerates lock.
- Hand-fix UI title string (`"OxDive"` → `"oxkite"` per casing ADR).
- Done when `cargo check` green + AC1 residual grep clean.

## S2 — brand assets (contracts 5-6)
- New `packaging/icon.svg`: faceted kite + tail on `#16171a` tile.
- Re-run `gen-icons.sh`; commit regenerated rasters.
- `ui/bar/view.rs` + `ui/overlay/{view,scene}.rs` consts → Oxidean dark
  tokens; title row gains `the kite` kicker line.
- Done when AC5/AC6 pass (`file icon.icns`, hex grep).

## S3 — docs + migration note (contract 7)
- README: retitle, kicker, "formerly OxDive" migration note covering env
  prefix + config-dir + binary rename.
- `docs/manual-testing.md`, `docs/release-secrets.md`,
  `docs/macos-granted-runtime.md`, `PLAN.md`, `docs/tech-stack`-equivalent
  standards file: sed already applied in S1 — hand-polish title/wording
  spots where lowercase `oxkite` reads wrong in prose.

## S4 — packaging smoke + gates (contract AC8, all ACs)
- `nfpm package` deb/rpm/archlinux on a staged dummy `oxkite` binary;
  `gen-pkgbuild.sh` render; `bundle.sh --dry-run` (plist sanity).
- Full gate: fmt, clippy -D warnings, workspace tests, deny, doc,
  `cargo xwin check --target x86_64-pc-windows-msvc`.
- `OXKITE_PROBE=1 ./target/debug/oxkite`; `oxkite doctor`.
- Residual `git grep` sweep incl. `Oxdive`/`OxDive` variants.

## Ship (post-merge, contract 8)
- `gh repo rename oxkite` → `git remote set-url` → `mv` local dir →
  `git ls-remote` verify → push any straggler doc URLs.
