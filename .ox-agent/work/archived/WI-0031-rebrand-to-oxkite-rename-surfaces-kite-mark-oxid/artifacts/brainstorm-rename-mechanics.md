# Cluster: rename mechanics

~143 live files; 4 case variants.

## Option A — scripted case-variant sweep, then verify (recommended)
- `git grep -l` + `sed` per variant (`oxdive`→`oxkite`, `OxDive`→`OxKite`→
  but see casing cluster — actually `OxDive`→`oxkite`/`Oxkite` per context),
  restricted to live tree (exclude `.ox-agent/work/archived`, `runtime`,
  `events.ndjson`, `target`, `.git`).
- `git mv` crate dirs + `oxdive.desktop`; `cargo metadata`/`check` regenerates
  `Cargo.lock`.
- Hand-edits where sed is wrong: `Oxdive.app` plist, README prose, UI title
  string, icon.svg.
- Pro: exhaustive, fast, reviewable via `git diff`. Con: needs a careful
  exclusion list.

## Option B — targeted per-file edits
- Pro: surgical. Con: 143 files → error-prone, slow, guaranteed misses.

## Option C — codemod via `fastmod`/`comby`
- Overkill; sed covers every pattern here (no contextual renames needed
  beyond case variants).

**Recommendation: A.** Guard rails: exclusions for history dirs, a
post-sweep grep for residual `oxdive|OxDive|OXDIVE|Oxdive`, then the full
gate suite.
