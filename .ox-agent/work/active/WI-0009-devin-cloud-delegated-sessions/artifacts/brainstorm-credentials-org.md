# Option analysis — credentials + org plumbing

`Bearer cog_…` auth and the `{org}` path segment.

## Credential sourcing

### Option A — env var name via `extra["api_key_env"]`, default `DEVIN_CLOUD_API_KEY` (RECOMMENDED)

Same pattern as compat's `api_key_env` handling (WI-0006 precedent —
the compat adapter already resolves keys by env-name through `extra`).
- ✅ Consistent with the existing adapter.
- ✅ Never in config files or CLI args — shell history safe.
- ✅ Missing key → `Event::Error` at first prompt, clean bar surfacing.

### Option B — direct token in `extra["api_key"]`

- ❌ Token ends up in `SessionCfg` → log/dump exposure risk. Rejected.

## Org resolution

### Option A — `extra["org"]`, CLI `--org` flag, env fallback `OXDIVE_DEVIN_ORG` (RECOMMENDED)

CLI: `oxdive run --provider devin-cloud --org jesse …`. Bar:
`shell_cfg()` already reads `OXDIVE_PROVIDER` — extend with
`OXDIVE_DEVIN_ORG`.
- ✅ Single org per session is the common case; zero config files.
- ⚠️ Two sources to document; precedence CLI > env, mirroring
  `--provider`/`OXDIVE_PROVIDER`.

### Option B — config file (`~/.config/oxdive/providers.toml`)

- ❌ Premature — no config file exists in the project yet; WI-10 is the
  right place to introduce one (custom instructions live there too).

## Errors

Missing org or key → `start()`/`prompt()` returns `Error` → loop
surfaces `Event::Error` + `Status(Failed)` — consistent with
compat's probe-failure path.
