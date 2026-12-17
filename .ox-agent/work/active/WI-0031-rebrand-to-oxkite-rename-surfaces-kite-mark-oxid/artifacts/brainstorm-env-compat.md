# Cluster: OXDIVE_* env migration

`OXDIVE_*` env vars are the config surface (model, base_url, voice, devin
extras, test gates). Pre-1.0, but the smoke-test muscle memory exists.

## Option A — hard rename, no shim (recommended)
- `OXDIVE_*` → `OXKITE_*` everywhere; note in README/manual-testing.
- Pro: one prefix forever, zero code. Con: anyone with env set silently
  loses config — acceptable pre-1.0 and only ever been set by Jesse.

## Option B — dual-read shim with deprecation warn
- `env("OXKITE_X").or(env("OXDIVE_X"))` + warn on old name.
- Pro: kind. Con: ~15 touch sites of shim code for a userbase of 1.

**Recommendation: A.**
