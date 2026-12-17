# WI-0031 discovery — OxDive → OxKite rebrand

## Intent

Rename the product to **OxKite** ("the kite") and port the Oxidean brand
language into the UI. The name was chosen in brainstorm: the tethered-hover
metaphor (summoned by chord, steered mid-flight, Esc×2 reels in, safety gate
= the string) plus the bird. Family grammar: `ox<x>` compact lowercase,
same class as `oxl`/`oxttp`.

## Rename surface (surveyed 2026-12-17)

Case variants across the live tree (excluding `.ox-agent/work/archived/**`,
`.ox-agent/runtime/**`): ~143 files.

| Variant | → | Where |
|---|---|---|
| `oxdive` | `oxkite` | crate names, `use oxdive_*`, binary, env prefix stem `OXDIVE_*`, config dirs, package names, URLs |
| `OxDive` | `OxKite` | bar title (`ui/bar/view.rs:122`), docs prose |
| `OXDIVE` | `OXKITE` | env vars `OXDIVE_MODEL`, `OXDIVE_BASE_URL`, `OXDIVE_PROBE`, `OXDIVE_VOICE_*`, `OXDIVE_TEST_DISPLAY`, `OXDIVE_DEVIN_*` … |
| `Oxdive` | `Oxkite` | `dist/Oxdive.app`, `Oxdive.app` refs in scripts/plist |

### Code
- `Cargo.toml` workspace members; `Cargo.lock` (regen via `cargo check`).
- `crates/oxdive/` → `crates/oxkite/`; `crates/oxdive-core/` → `crates/oxkite-core/`.
  `package.name`, `[[bin]] name`, `lib.name` fields.
- All `oxdive::`/`oxdive_core::` paths in ~40 source files.
- `dirs`/`ProjectDirs`-style config paths (`~/.config/oxdive`, XDG data dir) —
  grep `config_dir|data_dir|preference_dir`.
- `OXDIVE_*` env reads in `main.rs`, `session.rs`, `doctor.rs`, `voice/*`,
  `provider/*`, `e2e.rs`, testkit.
- `ui/bar/view.rs:122` title string; doctor/run output strings.

### Packaging
- `packaging/oxdive.desktop` → `oxkite.desktop` (+`Name=`, `Exec=`, `Icon=`).
- `nfpm.yaml` name/paths/homepage; `PKGBUILD*.template` pkgname
  `oxdive-bin`/`oxdive` → `oxkite-bin`/`oxkite`, URLs; `gen-pkgbuild*.sh`.
- `install.sh`/`install.ps1` binary + release URLs + paths.
- `macos/Info.plist` `CFBundleName`/`CFBundleIdentifier` (`com.oxidean.oxdive`
  → `com.oxidean.oxkite`); `bundle.sh`, `granted-check.sh` (`Oxdive.app`).
- `dist/Oxdive.app/Contents/Info.plist` — a committed fixture; rename to
  `dist/Oxkite.app/…` (and re-check whether `dist/` should be tracked at all).
- Icons: `packaging/icon.svg` + generated rasters (`gen-icons.sh` regen).

### CI
- `.github/workflows/ci.yml` — `-p oxdive` args, artifact names, paths.
- `.github/workflows/release.yml` — binary/asset names, target triples tarball
  prefixes, bundle names, PKGBUILD references.

### Docs + context
- `README.md` (title, tagline, kicker `the kite`, "formerly OxDive" note).
- `docs/**` incl. `manual-testing.md`, `release-secrets.md`, `research/*`,
  `macos-granted-runtime.md`, `tech-stack` in `.ox-agent/context/standards`.
- `PLAN.md` title + WI table references.
- `.ox-agent/context/project.yaml` `name: oxdive` → `oxkite`.
- `.ox-agent/context/{specs,decisions,research}/**` text (~90 files) —
  rewrite name references so future packets read the current name.
- `.ox-agent/config.yaml` name refs if any.
- `.githooks`, `scripts/` if present — grep.

### Preserved as history (DO NOT rewrite)
- `.ox-agent/work/archived/**` — 30 shipped WI dirs; verbatim provenance.
- `.ox-agent/runtime/**`, `events.ndjson` — journal/state.
- Git history/commits/tags.

## Brand surface

- **Mark**: `packaging/icon.svg` is a placeholder (cursor + dashed ring,
  off-palette blue). Oxidean mark = faceted octahedron in oxide oranges
  (raster `oxidean.dev/public/oxidean-mark.png`, squircle mask at
  `public/brand/squircle.svg`). OxKite mark: **faceted kite diamond in the
  same facet language** — vertical kite silhouette, oxide gradient facets
  (light TL → dark BR), thin tail with 2 bows so it reads "kite", on charcoal
  squircle/rounded tile `#16171a`. Regen rasters via `gen-icons.sh`.
- **Theme**: bar is a generic GitHub-dark palette (`view.rs` consts
  `0x0d1117/0x161b22/0x79c0ff/0x00e5ff/0x1f6feb`). Port Oxidean dark tokens:
  bg `#121212`, panel `#1b1d21`, border `#3f434c`, fg `#f0f3f6`, muted
  `#9da7b3`, primary/user/caret `#ff7b4a`, destructive `#f85149`, success
  `#3fb950`, warn `#d29922`, steel `#9aa4b2`. Overlay `view.rs` annotation /
  indicator colors → oxide accent family.
- **Voice**: lowercase mono kicker `the kite`; README tagline in the
  understated register ("an agent on a tether", no slogans).

## External surfaces (flag, do in-order at ship)
- GitHub repo `oxidean/oxdive` → `oxidean/oxkite` (`oxkite` is free).
  `gh repo rename`; local `git remote set-url`; GitHub keeps redirects.
- Local checkout dir `~/wsl-projects/oxidean-org/oxdive` → `…/oxkite`.
- oxidean.dev product page/docs bundle wiring — separate repo, separate work.
- crates.io publish names — deferred (no publish plans yet).

## Risks
- `Cargo.lock` churn is large; regen, don't sed.
- String literals that must NOT rename: SkyDive citations in research docs
  (`docs/research/skydive.md` quotes the OpenAI feature name — that's
  fine verbatim? it's "SkyDive" not "OxDive" — no clash).
- `OXDIVE_*` env vars are user-facing; rename is breaking for anyone with
  them set — acceptable pre-1.0, note in README/manual-testing.
- `.desktop`/`Icon=` names must match installed icon filename.
