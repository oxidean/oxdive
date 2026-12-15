# Discovery — WI-0009: Devin Cloud delegated sessions

## Intent (PLAN.md WI-9)

Devin Cloud REST transport → task delegation + status surfacing in the
bar. Unlike every other provider, Devin Cloud drives **its own** machine —
no local actuation, no screenshots, no overlay. The useful OxDive mode:
hand Devin a task, watch it run, steer, cancel.

## Existing seams (verified in code)

- `Session` SPI fits unmodified: `prompt` = create session,
  `steer` = POST message, `cancel` = cancel endpoint,
  `take_events` = poll loop → synthesized `Event`s. A delegated session
  simply never emits `Event::ActionBatch` — `SessionLoop` already handles
  that (all arms are generic; `on_batch` never fires).
- `SessionCfg.extra` is the adapter-key channel — carries `org`,
  `repos`, `max_acu_limit`, `api_key_env`, etc.
- Bar launch path free: `shell_cfg()` reads `OXDIVE_PROVIDER`; the
  provider dispatch arm in `run_session_parts` is one `match` arm away.
- `UiSink`/`Event` surface already renders `Chunk`/`Status`/`Done`/`Error`
  — delegated status maps cleanly (`Status(Thinking|Acting)` while
  running, `Done{summary}` on terminal).
- Provider id convention: `"acp"` / `"acp:<name>"` arms in
  `run_session_parts` (main.rs:479–486). New arm: `"devin-cloud"`.

## API surface (research digest `providers.md` §4)

- `POST /v3/organizations/{org}/sessions` — body:
  `{prompt, repos?, max_acu_limit?, structured_output_schema?, …}`.
- `GET  …/sessions/{id}/messages` — poll-only (no streaming/webhooks);
  needs backoff poll → diff → synthesize Events.
- `POST …/sessions/{id}/messages` — steer; auto-resumes suspended.
- Auth: `Bearer cog_…` service token — must come from env var
  (`SessionCfg.extra["api_key_env"]`, default e.g. `DEVIN_CLOUD_API_KEY`),
  never config files.
- Cancel/status endpoints need a docs pass — the digest doesn't pin
  them (implementation discovers or degrades to local-cancel-only).

## Design questions for brainstorm/spec

1. **Poll cadence** — token-bucket/backoff shape (e.g. 1s→8s cap,
   jitter); balance UI freshness vs API politeness.
2. **Event synthesis** — message list is append-mostly; synthesize
   `Chunk` per new Devin message, `Status` from the session status enum,
   `Done` on terminal (`finished`/`suspended`/`expired`?). Message→Event
   mapping needs the real API shape (docs probe).
3. **Cancel semantics** — cancel endpoint vs. local-only teardown;
   `Session::cancel` contract wants best-effort remote cancel.
4. **Steering surface** — `steer()` is text-only today; Devin's message
   POST takes more (attachments?). Keep it text-only per the SPI.
5. **Credential UX** — missing key → clean `Error` event at start,
   not a panic; bar path surfaces it in the transcript.
6. **Structured output** — `structured_output_schema` gives a typed
   result channel → could surface as `Done{summary}` or a final Chunk;
   decide whether WI-9 uses it or stays text-only.
7. **`--org` plumbing** — CLI flag → `extra["org"]`; bar path needs
   env/config fallback (`OXDIVE_DEVIN_ORG`?).

## Test strategy

- `wiremock` again for the REST surface (session create, message poll
  paging, steer, cancel) — hermetic.
- Poll loop testable via injected interval (tiny in tests).
- Session lifecycle test through `SessionLoop` — verify a delegated
  session renders status without actuating.

## Risks

- **Poll-only** means latency: status updates trail reality by poll
  interval; acceptable for delegation UX.
- API shape may have drifted from the research — first impl task is a
  docs probe + a `curl` shape-check against the real API with Jesse's
  org (needs the token locally — it's already used for `devin` CLI?).
- Token scoping: `cog_…` service user vs org API key — which does the
  v3 API want? Verify during impl with a real `--dry` probe if creds
  exist on this box.
