# Implementation plan — WI-0009: Devin Cloud delegated sessions

Spec: `artifacts/spec.md`. ADRs: `devin-cloud-delegated-sessions`,
`delegated-poll-synthesis`. Single-file feature + wiring — ~500 LOC.

## S1 — `provider/devin_cloud.rs` core (red → green)

- `DevinCloudCfg::from_session_cfg(&SessionCfg)` — org required,
  api_key_env default `DEVIN_CLOUD_API_KEY`, poll_ms default 2000,
  repos as string-or-array, api_base default `https://api.devin.ai`,
  `client` with 15s timeout.
- `DevinCloudProvider` / `DevinCloudSession` skeletons implementing
  `Provider`/`Session`; poll task stub.
- **Tests first** (`provider/tests_devin.rs` or `#[cfg(test)]` module):
  cfg parsing (org missing→Err, api_key_env default, repos both shapes),
  jitter range math.
- Gate: `cargo test -p oxdive devin` — wait, provider lives in the bin:
  `cargo test -p oxdive-bin`… (crate name: `oxdive` bin target; check
  manifest — tests go in `src/provider/tests_devin.rs`).

## S2 — REST surface + lifecycle (red → green)

- `prompt()`: POST `/v3/organizations/{org}/sessions`; store id; spawn
  poll task; emit `Status(Thinking)` + create Chunk. Second+ prompt →
  steer path.
- `steer()`: POST `/sessions/{id}/messages`; pre-create → `Error` event.
- `cancel()`: best-effort POST `/sessions/{id}/suspend`; shutdown poll;
  `Status(Done)`.
- **wiremock tests**: create shape (auth header, body fields), steer
  pre/post create, cancel calls suspend then tears down (poll task
  join asserted), prompt-while-live → messages endpoint.

## S3 — Poll + event synthesis (red → green)

- Cursor-diff message list (`last_seen_id`, count fallback); `Chunk`
  per new Devin message.
- Status map per ADR; terminal → `Done`/`Error` once → task exit.
- Poll HTTP failure → `Error` + exit. Cursor advances on send only.
- **Tests**: scripted wiremock responses — paging diffs, each status
  mapping, unknown status, terminal-once, poll failure, channel-full
  pause (small-cap channel + slow consumer).

## S4 — Wiring + CLI/env surface

- `provider/mod.rs`: `pub mod devin_cloud;`.
- `main.rs`: `"devin-cloud"` dispatch arm; `--org` + repeatable `--repo`
  flags → `extra`.
- `ui/bar/shell.rs`: `OXDIVE_DEVIN_ORG` → `extra["org"]` fallback.
- **Tests**: `shell_cfg` env fallback (env injection pattern already
  used for OXDIVE_PROVIDER?), `run` arg parse for new flags.
- Gate: `cargo test -p oxdive`, `oxdive run --provider devin-cloud`
  without org → clean error path.

## S5 — Env-gated live test + docs

- `#[ignore]` test: `OXDIVE_TEST_DEVIN_CLOUD=1` + key + org → real
  create, one poll, cancel. Skipped by default.
- Comment the API-shape caveat at `api_base` (v3 assumed; impl verified
  against docs response shapes during dev).
- Full gate sweep + `git commit`.

## S6 — Stage outputs

- tdd `output.json` → collect → `implementation` run → `output.json`
  → collect. Commit `feat: WI-0009 Devin Cloud delegated sessions`.

## Deviations allowed

- Endpoint shapes (field names, status enum literals) may differ from
  research — implementation follows actual Devin API docs/observed
  responses; divergences recorded in the impl output + spec amended
  if the contract changes.
