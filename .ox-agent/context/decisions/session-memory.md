# Decision: session memory = transcript journal, not resume

Status: accepted 2026-12-15 (WI-0010 brainstorming).
Analysis: `work/active/WI-0010-*/artifacts/brainstorm-memory.md`.

## Decision

"Session memory" for WI-10 means a **durable transcript journal** —
recall and audit, not provider-history resume.

- `MemorySink<U: UiSink>` tee-wraps the session's UI sink; every
  `chunk/status/warn/ask` line appends to
  `~/.local/share/oxkite/sessions/<id>.jsonl` (dir 0700, files 0600 —
  transcripts can contain secrets).
- Header line: `{id, task, provider_id, model, started_at}`; footer:
  `{ended_at, final_status}`.
- Retention: newest 50 sessions kept; GC on write.
- CLI: `oxkite sessions list` (20 recent: id, task, status, when) and
  `oxkite sessions show <id>` (transcript dump).
- Wrap point: `run_session_parts` — provider-agnostic, sees the exact
  rendered stream (chunks, asks, warns, steers) with zero SessionLoop
  changes.

## Rationale

- The honest scope: recall/audit is uniformly available;
  provider-history *resume* is not — compat history is serializable but
  ACP agents own their history and Devin Cloud resumes server-side.
  There is no honest uniform resume abstraction.

## Rejected

- **Provider-history resume (`--resume`)** — provider-specific;
  deferred until real demand. The journal design leaves room (stores
  provider_id + ids needed for a future delegated-resume).
- **RAG over past sessions** — out of scope.

## Risks

- Transcript capture includes provider output that may contain secrets
  — mitigated by 0600/0700 perms; documented as a caveat rather than
  adding redaction complexity in v1.
