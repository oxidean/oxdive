# WI-0031 ship readiness — oxkite rebrand

## What ships
- Rename: crates oxkite{,-core}, binary oxkite, OXKITE_* env, Oxkite.app,
  packaging/CI/docs — 182 files, zero live-tree residue
- Brand: faceted kite mark + Oxidean dark token theme + 'the kite' kicker
- README migration note; 4 ADRs; spec promoted to context/specs/

## Evidence
- 313 tests 0 fail; clippy -D warnings; fmt; deny; xwin windows check
- OXKITE_PROBE caps live; oxkite doctor branded
- nfpm deb/rpm/archlinux + PKGBUILD renders produce oxkite artifacts
- PR #3 CI run 50048815039 (in flight at gate time)

## Rollback
- Code: revert merge commit / the branch — self-contained
- Repo name: `gh repo rename oxdive` — instant, reversible
- Env prefix: OXDIVE_* values must be re-set manually (no shim by design)

## Post-merge (AC9)
`gh repo rename oxkite` → `git remote set-url origin
git@github.com:oxidean/oxkite.git` → `mv` local dir → `git ls-remote`
verify → done. Redirects keep old URLs working.
