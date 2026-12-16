# WI-0017 discovery — resilient tool-mode probe

## Finding (smoke + CI confirmed)

`CompatProvider::start` runs one probe request with
`tool_choice: "required"`; ANY failure — transport error, non-2xx,
unparseable body, or a response without `tool_calls` — degrades the
whole session to `Mode::JsonPrompt` permanently (compat/mod.rs:156-199).

Observed twice in the wild:

1. **Ninfer smoke** (`ninfer-serve`, qwen3.8-27b): endpoint 400s on
   `tool_choice: "required"` — native `tool_calls` work fine when the
   field is omitted (verified with a direct curl: `finish_reason:
   "tool_calls"`). Session ran JsonPrompt for every turn.
2. **CI e2e-live** (ollama `qwen3:1.7b`): run 49798663108 logged
   `mode: JsonPrompt`; qwen3-vl:4b leg also degraded. Either the same
   `required` rejection or a model-still-loading timing hit — both are
   the same brittleness class.

Cost of a wrong degrade: JsonPrompt mode never sends the tool schema
(WI-0020 consequence — model must guess action names), results can't
carry tool-call ids, and the session visibly reports the degraded mode
to the user.

## Code surface

- `probe(http, cfg) -> Mode` — compat/mod.rs:156-199. Two attempts, but
  attempt-2 only fires on *malformed batch args*; every other failure
  returns immediately.
- Mode consumers: `CompatSession::new` (line 249 — JSON addendum),
  spawn_round (522 — `tools: None` + `tool_choice: None` in JsonPrompt).
- Modes: `BatchedTools` (one call, array args), `PerActionTools` (one
  call per action), `JsonPrompt` (schema in prose).
- `post()` (202-223) — headers + send; transport errors surface as
  `reqwest::Error`.
- Existing tests: `provider/compat/tests.rs` — wiremock recipes incl.
  `tool_call_response`, `received_requests` body journal (assert
  shapes against real wire traffic).

## Failure classes the probe must survive

- **Schema rejection**: 400/422 on `tool_choice:"required"` while the
  endpoint otherwise supports tools (Ninfer, older ollama, llama.cpp
  server variants, some LiteLLM routes). Detectable: retry the same
  request without `tool_choice` (or `tool_choice:"auto"`).
- **Transient**: model still loading / cold start (ollama first pull,
  vLLM warmup) — transport error or 5xx, sometimes a long hang.
  Detectable by class (connect/timeout error, 502/503/500) → bounded
  retry with backoff before degrading.
- **Prose answer**: model replied with content instead of a tool call
  even though tools work — today this settles JsonPrompt; a one-shot
  retry without `required` conflates it with the schema-rejection
  class. Worth separating: content-only-after-retry is the honest
  JsonPrompt signal.
- **Genuine no-tool endpoint**: pure chat models/servers — must still
  settle JsonPrompt correctly (probe must not loop forever or force
  tools on a toolless endpoint).

## Design space (for brainstorm)

- **A. Probe retry ladder** — required → (400-class) retry w/o
  tool_choice → (transport/5xx) bounded backoff retry → classify from
  the first informative response. Keeps one-shot probe shape; fixes
  both observed degrades.
- **B. Optimistic mode** — skip the probe; assume ToolCalls, degrade
  on first real-turn failure. Zero probe brittleness but burns a real
  user turn on toolless endpoints and mixes modes in history.
- **C. In-flight upgrade** — start JsonPrompt, upgrade to ToolCalls on
  evidence. Mid-session mode flip contaminates message history
  (JSON-in-content vs tool_calls) — likely rejected on complexity.
- **D. Manual override** — `--mode toolcalls|jsonprompt|auto` flag /
  `SessionCfg.extra["mode"]`; keeps auto probe as default, lets users
  pin known-good endpoints. Orthogonal to A — small, composable.
- **E. Both A+D** — resilient probe as default plus an escape hatch.
  A fixes the diagnosed cases; D covers the long tail of endpoints
  whose quirk isn't yet known.

## Open questions

- Should probe failure classes surface distinctly in the `mode:` chunk
  (e.g. `mode: JsonPrompt (probe: endpoint rejected tool_choice)`)?
  Cheap observability win — user sees *why* the session degraded.
- Backoff budget: model-load waits can be tens of seconds; how long
  may `start()` block before giving up? (Jesse's Ninfer took ~30s to
  serve its first response after `docker start`.)
- Does `tool_choice` omission change the wire in a way LiteLLM/vLLM
  dislike? (`tool_choice: None` already serializes absent — verify no
  `null` leaks on the wire.)
