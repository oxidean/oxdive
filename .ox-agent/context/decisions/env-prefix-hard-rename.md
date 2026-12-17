# Decision: OXDIVE_* → OXKITE_* hard rename, no compatibility shim

Status: decided (WI-0031 ADR, 2026-12-17)

## Context

`OXDIVE_*` env vars are the config surface. Pre-1.0 with a single user; a
dual-read shim costs ~15 touch sites for no audience.

## Decision

- Every env var renames in one sweep: `OXDIVE_MODEL`, `OXDIVE_BASE_URL`,
  `OXDIVE_PROBE`, `OXDIVE_VOICE_*`, `OXDIVE_TEST_DISPLAY`, `OXDIVE_DEVIN_*`,
  `OXDIVE_ACP_*`, etc. → `OXKITE_*`.
- No fallback reads of the old names. README + manual-testing note the new
  prefix.

## Consequences

- Anyone with `OXDIVE_*` set silently loses config until renamed —
  documented in the migration note; userbase is pre-release.
