# Decision: compat transport — SSE w/ fallback, vision flag, history compaction, wiremock

Status: accepted 2026-12-15 (WI-0006 brainstorming).
Options analysis: `work/active/WI-0006-*/artifacts/brainstorm-transport.md`.

## Decision

- **Streaming**: `stream: true` by default; SSE parsed by ~80 lines of
  hand-rolled framing over `reqwest::bytes_stream` (delta reassembly is
  ours regardless — index-keyed `tool_calls` merge); one-shot fallback
  to `stream: false` on 4xx/5xx or malformed first frame, sticky for
  the session. `Event::Chunk` per text delta.
- **Vision**: `SessionCfg.extra["vision"] == true` gates attaching
  `Observation.frame` as a `data:image/png;base64` content part
  (long-edge ≤1568). Not auto-probed — explicit flag only.
- **History compaction**: images stripped from all but the newest turn;
  `max_turns` (default 40) drops oldest tool-round pairs (never system
  prompt or initial task); `max_context_chars` (default ~200k, char/4
  token estimate) → compact harder, then `Event::Error` — never
  silently truncate mid-JSON.
- **Test seam**: `wiremock` dev-dependency for adapter HTTP tests;
  `FakeComputer` + scripted `Session` impl for the orchestrator.

## Rationale

- SSE delivers the SkyDive "narrates while working" feel; the fallback
  keeps quirky compat servers (some 400 on `stream`) functional.
- No new dep for SSE framing — `bytes_stream` is already in the tree.
- Char-cap compaction is honest and cheap; real tokenizers per-model
  are out of scope.

## Rejected alternatives

- `eventsource-stream` crate — saves ~80 lines for a new dep; rejected.
- Always-attach frames — bills tokens and confuses non-VL models.
- Hand-rolled TcpListener fixture — reimplements HTTP chunking/SSE
  badly; `wiremock` is the standard.

## Risks accepted

- Hand-rolled SSE: framing bugs are possible; mitigated by wiremock
  SSE fixtures covering split deltas, `[DONE]`, keepalive comments.
