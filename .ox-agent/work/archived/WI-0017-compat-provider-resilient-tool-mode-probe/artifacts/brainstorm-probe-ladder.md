# Brainstorm — probe strategy

## Option A: probe retry ladder (recommended)

Extend `probe()` from one-shot to a classified ladder:

1. Attempt with `tool_choice: "required"` (current request).
2. On 400-class response → retry identical request with
   `tool_choice` absent. A tool_calls reply settles the same mode;
   this separates "endpoint can't parse `required`" from "endpoint
   has no tools".
3. On transport error / 5xx → bounded backoff retry (e.g. 3 tries,
   2s/5s/10s) covering model-load windows.
4. Content-only reply after the full ladder → honest JsonPrompt.

*Pros:* fixes both observed degrades (Ninfer 400, ollama cold start);
keeps the single-probe shape and mode-before-first-turn guarantee;
each failure class maps to a distinct observable reason.
*Cons:* more probe code; start() can block up to the backoff budget.

## Option B: optimistic mode, degrade on first real turn

Assume ToolCalls; if the first real turn 400s or returns prose,
re-classify mid-session.

*Pros:* zero probe brittleness; no startup latency.
*Cons:* burns a real user turn on toolless endpoints; history gets
contaminated (tool_calls in a session that flips to JSON); the mode
announcement can be wrong — strictly worse UX than a slow probe.
Rejected: wrong-mode cost lands on the user's real request.

## Option C: in-flight upgrade

Start JsonPrompt, upgrade on evidence the endpoint does tools.

*Rejected:* a JsonPrompt session's history is already JSON-in-content;
upgrading mid-history interleaves two wire dialects the model then has
to disambiguate. High complexity for a benefit the ladder gives at
start().

## Option D: manual mode override (composes with A)

`SessionCfg.extra["tool_mode"] = "toolcalls"|"jsonprompt"|"auto"`
(default auto = probe ladder); `--set tool_mode=...` and env
`OXDIVE_TOOL_MODE`. A pinned mode skips the probe entirely.

*Pros:* escape hatch for endpoint quirks we haven't seen; cheap;
*Cons:* none real — pinning wrong is user error, visible in `mode:`.

## Recommendation

A + D: the ladder fixes every diagnosed case automatically; the
override covers the long tail and makes CI legs able to pin a known
mode deterministically.
