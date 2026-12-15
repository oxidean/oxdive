# Brainstorm: transport details — SSE, vision attach, history, test seam

## Q1: streaming

- **Option A — SSE always** (`"stream": true`, parse `data:` lines, reassemble index-keyed `tool_calls` deltas, emit `Event::Chunk` per text delta). Best UX parity (SkyDive narrates while working); `reqwest::bytes_stream` + ~80 lines of SSE parser, or `eventsource-stream` crate.
- **Option B — non-streaming only.** Simplest; no `Chunk` events — UI transcript silent until actions land.
- **Option C — SSE with one-shot fallback**: attempt `stream:true`; on HTTP 4xx/5xx or a malformed first frame, retry the same request with `stream:false` and mark the session non-streaming. (Reqwest supports `bytes_stream` natively; adding `eventsource-stream` for ~80 lines of parsing is a defensible dep either way — spec decides crate vs hand-roll; hand-roll preferred to keep dep tree lean: SSE framing is trivial, the hard part is delta reassembly which we own regardless.)

**Recommendation: C, hand-rolled SSE.** Streaming is SkyDive's feel; silent fallback keeps weird servers working.

## Q2: vision attach

- `Observation.frame` (when present) → PNG (scale ≤1568px on long edge, JPEG-quality tradeoff: PNG for fidelity vs JPEG for tokens — pick PNG≤scale for v1, decide knobs in spec) → `data:image/png;base64,…` in a `content` array part, AX tree as text part.
- **Gate**: `SessionCfg.extra["vision"]` bool (default **off**) + probe-independent. Vision can't be reliably probed — a VL-flagged model that isn't just produces garbage; explicit flag is honest.
- **Frames in history**: strip images from all but the last turn unconditionally (providers bill/attend poorly to stale frames — SkyDive sends continuous video, we send the latest keyframe).

## Q3: history/compaction policy

- Keep: system prompt, all user/assistant text, tool_call/result text.
- Strip: `image_url` parts older than the newest turn.
- Cap: configurable `max_turns` (default ~40) — beyond it, drop oldest tool-round pairs, never the system prompt or the initial user task.
- Token estimation: skip real tokenizers — char-count guardrail (~4 chars/token) with a `max_context_chars` cap (default 200k) → on exceed, compact harder then `Event::Error` (don't silently truncate mid-JSON).

## Q4: mock test seam

`wiremock` dev-dependency (async, matchers, response templating, record-and-verify) — the standard; a hand-rolled `TcpListener` fixture reimplements HTTP/1.1 chunking for SSE and becomes its own bug farm. `wiremock` it is; dev-dep only, never ships.

## Convergent recommendation

SSE-with-fallback (hand-rolled), vision behind `extra["vision"]` + always-strip-old-frames, char-cap compaction, `wiremock` dev-dep.
