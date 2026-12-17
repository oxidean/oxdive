# Cluster: external rename ordering

## Option A — repo rename after code lands and CI is green (recommended)
- Sequence: branch `rename/oxkite` → full rename + brand → PR → green CI →
  merge → `gh repo rename oxkite` → local `git remote set-url` + `mv` dir →
  push.
- Rationale: GitHub redirects old URLs for git ops, so the rename is safe
  anytime; doing it last means the PR lands on a repo named after the
  product it now is, and CI evidence attaches to `oxdive` history cleanly.
- Alternative considered: rename repo first — forces every subsequent CI
  badge/link/doc URL to be right immediately; strictly more risk.

## Option B — rename everything in one atomic step
- Same outcome, less reviewable.

## Deferred surfaces (out of this WI, tracked in PLAN backlog)
- oxidean.dev product page + docs bundle wiring (separate repo).
- crates.io reservation (no publish plans).
- AUR package names follow the rename automatically via templates.
