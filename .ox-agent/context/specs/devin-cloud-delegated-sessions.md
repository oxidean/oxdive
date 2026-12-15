---
covers:
  - crates/oxdive/src/provider/devin_cloud.rs
  - crates/oxdive/src/provider/mod.rs
  - crates/oxdive/src/main.rs
  - crates/oxdive/src/provider/devin_cloud.rs (impl + inline wiremock tests)
---

# Spec — WI-0009: Devin Cloud delegated sessions

A `devin-cloud` provider adapter: delegate a task to a Devin Cloud
session and surface its progress in the bar/transcript. No local
actuation — the adapter never emits `Event::ActionBatch`.

Decisions: `context/decisions/devin-cloud-delegated-sessions.md`,
`context/decisions/delegated-poll-synthesis.md`.

## Contracts

### 1. `DevinCloudProvider` (`provider/devin_cloud.rs`)

```rust
pub struct DevinCloudProvider;             // Provider impl
pub struct DevinCloudCfg {
    pub api_base: String,                  // default https://api.devin.ai
    pub org: String,                       // extra["org"] — required
    pub api_key_env: String,               // extra["api_key_env"], default "DEVIN_API_KEY"
    pub poll: Duration,                    // extra["poll_ms"], default 2s
    pub repos: Vec<String>,                // extra["repos"] (string or array)
    pub max_acu_limit: Option<u32>,        // extra["max_acu_limit"]
    pub title: Option<String>,             // extra["title"] — forwarded to create
    pub client: reqwest::Client,
}
```

`start(cfg)` resolves `DevinCloudCfg` from `SessionCfg.extra` and
returns a `DevinCloudSession`. **Missing `org` → `Err`** (config
error surfaces as a normal provider failure → `Event::Error` + fail).
Missing/empty api-key env → `Err` on first `prompt()` (session can't be
created without it — no early network call just to validate).

### 2. `DevinCloudSession` (`Session` impl)

Holds `{cfg, session_id: Mutex<Option<String>>, tx/rx channel pair,
poll_task: AbortHandle-ish, create_fut latch}`.

- `prompt(p)` — first call: `POST {api_base}/v3/organizations/{org}/sessions`
  `{prompt: p.text, repos?, max_acu_limit?}` — when
  `extra["instructions"]` is set (WI-0010), `prompt` becomes
  `[User instructions]\n{instructions}\n\n{p.text}` → store `session_id`, spawn
  poll task, `Status(Thinking)` + `Chunk("delegated to Devin Cloud
  session {id}")`. **Subsequent `prompt()` calls degrade to `steer`.**
  `p.observation`/`p.results` ignored (documented).
- `steer(text)` — `POST {api_base}/v3/organizations/{org}/sessions/{id}/messages`
  `{message: text}`. Pre-create → `Event::Error("no session to steer")`.
- `cancel()` — best-effort `POST …/sessions/{id}/archive` when a
  session exists (warn-level error tolerance), then always: shutdown
  the poll task, emit `Status(Done)`. Pre-create → local teardown only.
- `take_events()` — once-only receiver handout (SPI contract).

### 3. Poll task (internal)

`tokio::select!` on `{jittered interval | shutdown}`:
- `GET …/sessions/{id}/messages` each tick.
- Cursor-diff: track last-seen message id; emit `Chunk` per new message
  (Devin-authored ones; user-authored echoes may be filtered by role).
- Map session `status` → `SessionStatus` per the poll-synthesis ADR;
  unknown statuses → `Thinking` + raw Chunk (forward-compatible).
- Terminal (`finished`/`expired`/`failed`/`killed`) → `Done{summary}`
  or `Error` exactly once → task exits.
- 4xx/5xx poll failures → `Error` event + task exits (no silent hang).
- Cursor advances only on successful `tx.send` — full channel pauses
  rather than drops (SPI backpressure contract).

### 4. Wiring

- `provider/mod.rs` — `pub mod devin_cloud;`.
- `main.rs` provider dispatch — `"devin-cloud"` arm.
- CLI: `oxdive run --provider devin-cloud --org ORG [--repo R…] <task>`
  (`--org` → `extra["org"]`, repeatable `--repo` → `extra["repos"]`).
- Bar path — needs **zero code**: `DevinCloudCfg::resolve` falls back
  to the official `DEVIN_ORG_ID` env var, so
  `OXDIVE_PROVIDER=devin-cloud DEVIN_ORG_ID=… oxdive` works as-is.
  (Amended: originally proposed an invented `OXDIVE_DEVIN_ORG` shell
  fallback — official env name is strictly better.)
- Jitter: ±25% uniform on the configured interval.

## Acceptance criteria — all verified 2026-12-15 (gates green; wiremock coverage per AC8; AC10 env-gated live test present)

1. `oxdive run --provider devin-cloud --org O <task>` with
   `DEVIN_API_KEY` set creates a session and streams synthesized
   events to the console sink (verified via wiremock).
2. `steer` posts to the messages endpoint; pre-create steer errors.
3. `cancel` calls the remote archive endpoint (docs
   have no suspend verb — archive is the closest documented close) (best-effort) and always
   tears down the poll task — no leaked tasks after `cancel` or `Done`.
4. Poll synthesizes `Chunk` per new message exactly once (cursor monotonic);
   status enum maps per the ADR; unknown statuses degrade to `Thinking`.
5. Terminal statuses emit `Done`/`Error` exactly once and stop polling.
6. Missing org or missing api-key → `Event::Error`, no panic, no request
   fired without auth header.
7. `OXDIVE_PROVIDER=devin-cloud DEVIN_ORG_ID=org-x` makes bar-launched
   sessions use the adapter (shell_cfg path — unit-tested).
8. Hermetic tests cover create/steer/cancel/poll-diff/status-map/error
   paths via `wiremock` (WI-0006 harness pattern).
9. Full gate sweep green: `cargo test --workspace`, `clippy
   --all-targets -D warnings`, `cargo fmt --check`, `cargo deny check`,
   `cargo doc --no-deps`, `cargo check --target x86_64-pc-windows-msvc
   -p oxdive-core` (unchanged core) + bin linux check.
10. Env-gated live test `#[ignore]` hits the real API only when
    `OXDIVE_TEST_DEVIN_CLOUD=1` + `DEVIN_API_KEY` + `DEVIN_ORG_ID`
    are set (skipped by default).

## Non-goals

- `structured_output_schema` typed results (ADR: deferred).
- Streaming/webhooks (API doesn't offer them).
- Devin Cloud driving **our** machine — that's the `acp:` provider path,
  already shipped in WI-0008.
- Config files for org/creds (WI-10 seam).
