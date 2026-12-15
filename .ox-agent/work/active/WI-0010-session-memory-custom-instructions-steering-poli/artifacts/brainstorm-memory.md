# Option analysis — session memory

What persists after a session ends, and where.

## Option A — transcript-tee recorder, XDG data dir (RECOMMENDED)

`MemorySink<U: UiSink>` wraps the real sink — every `chunk/status/
warn/ask` op appends to `~/.local/share/oxdive/sessions/<ulid-or-
ts>.jsonl` (append-only lines: `{ts, kind, text}`).

- Header line: `{task, provider_id, model, started_at}`; footer on
  close: `{ended_at, final_status}`.
- Cap: rotate by count — keep latest N=50 sessions, GC on write.
- Perms: 0700 dir, 0600 files — transcripts may contain secrets.
- CLI: `oxdive sessions list` (recent 20, task+status+when),
  `oxdive sessions show <id>` (dump transcript). No resume yet.
- ✅ Zero SessionLoop changes — the tee sees the exact UI stream,
  including provider chunks, gate asks, warnings, steers.
- ✅ Provider-agnostic — sits below the provider layer entirely.
- ❌ Not true resume: history ≠ provider context. (Honest scope.)

## Option B — provider-history persistence → real resume

Serialize `CompatSession`'s message history; `--resume <id>` reloads.
- ✅ Actual continuity for compat.
- ❌ Provider-specific (devin-cloud resumes remotely anyway via
  session id; ACP agents own their history) — the uniform abstraction
  doesn't exist. Bigger surface, questionable value. Defer; revisit if
  resume demand materializes.

## Option C — memory files the model can search (RAG-ish)

Index past sessions into context.
- ❌ Way out of scope; needs retrieval design.

## Recommendation

A — transcript memory + `sessions list/show`. It's the honest version
of "session memory" for WI-10: recall + audit, not resume.
