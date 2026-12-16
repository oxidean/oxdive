# Decision: Devin Cloud sessions are a plain `Session` impl (delegated mode)

Status: accepted 2026-12-15 (WI-0009 brainstorming).
Analysis: `work/active/WI-0009-*/artifacts/brainstorm-session-shape.md`,
`brainstorm-steer-cancel.md`.

## Decision

Devin Cloud implements the existing `Provider`/`Session` SPI —
`provider_id: "devin-cloud"` — with **no trait changes**. The delegated
character is expressed through the event stream (it never emits
`Event::ActionBatch`), not through types.

Lifecycle mapping:

- `prompt()` — first call does `POST /v3/organizations/{org}/sessions`
  and stores `session_id`; **prompt-while-live degrades to `steer`**
  (same endpoint family, documented contract).
- `steer(text)` — `POST …/sessions/{id}/messages`; auto-resumes
  suspended sessions server-side.
- `cancel()` — best-effort remote cancel/suspend **then** unconditional
  local teardown (drop the poll task). Esc×2 must mean STOP — a session
  that keeps running remotely after local cancel is a safety violation.
  Remote-call failure is non-fatal: local teardown proceeds and a
  `Chunk` records it (`Event::Error` is loop-terminal in `SessionLoop`
  — using it for a best-effort cleanup failure would misfire; amended
  during WI-0009 code review).
- `steer()` before the first `prompt()` — `Error` event (nothing to
  steer). `cancel()` pre-create — local teardown no-op.

Credentials/org live in `SessionCfg.extra`:

- `extra["api_key_env"]` — env var name, default `DEVIN_CLOUD_API_KEY`;
  the token itself never enters `SessionCfg`.
- `extra["org"]` — required; CLI `--org`, env fallback
  `OXDIVE_DEVIN_ORG` (mirrors `--provider`/`OXDIVE_PROVIDER`).
- `extra["repos"]`, `extra["max_acu_limit"]` — optional, forwarded into
  the create body.

## Rationale

- The `provider-spi` ADR mandates one SPI shape across all four
  transports; delegated sessions were an anticipated case
  ("Devin REST (poll → synthesized events)").
- `SessionLoop` and the bar need zero changes — a session emitting only
  `Chunk`/`Status`/`Done`/`Error` already renders correctly.

## Rejected

- **Eager create in `start()`** — the task text arrives via `prompt`,
  not `SessionCfg`; eager create forces task-smuggling through `extra`.
- **`DelegatedProvider` parallel trait** — fragments the SPI for zero
  benefit; the bar cannot distinguish delegated vs local anyway.
- **Local-only cancel** — violates the Esc×2-means-stop contract.
- **Config file for org/creds** — premature; `~/.config/oxdive/` is
  WI-10's seam.

## Risks

- Exact v3 endpoint names/status enum values need a docs/API probe
  during implementation — the research digest is one layer removed
  from primary docs. The session-status→`SessionStatus` map tolerates
  unknown variants (→ `Thinking` + raw text Chunk), so drift degrades
  gracefully rather than breaking.
