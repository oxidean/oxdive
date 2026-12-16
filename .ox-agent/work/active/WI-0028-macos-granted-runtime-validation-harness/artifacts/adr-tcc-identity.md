# ADR: TCC identity — dual .app / terminal paths

## Decision
The harness supports both identities: prefer the signed `.app`
(bundle.sh, WI-0015) when a signing cert produced one; fall back to
the cargo-dev path where grants bind to the launching terminal.

## Rationale
TCC binds grants to the responsible process: cargo-run binaries
inherit the terminal app's grants (Terminal/iTerm needs the three
permissions), while a stable-identity signed .app owns its own
grants. Both are real usage; forcing .app would make the harness
depend on a cert Jesse may not have configured yet.

## Consequences
- granted-check.sh prefers ./dist/*.app when present+signed, else
  cargo path; the report prints which identity was used.
- Docs name the terminal-identity caveat: prompts may target the
  terminal app on first run.
