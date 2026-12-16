# Brainstorm — verification strategy

## Question

How do we prove the ladder handles each failure class without a live
endpoint per class?

## Options

**A. Wiremock scripted servers (recommended)** — the existing
`provider/compat/tests.rs` seam: wiremock mounts status-then-success
sequences. Cases:

- 400 on `required` → 200+tool_calls without it → `BatchedTools`
- 503 → 503 → 200+tool_calls → mode after backoff
- 503 ×4 → JsonPrompt + reason chunk mentions probe unreachable
- 200 with prose content (no tool_calls) → JsonPrompt, reason =
  prose answer
- `tool_mode=toolcalls` pinned → zero probe requests on the wire
  (assert `received_requests` count == turn requests only)
- `tool_mode` override via `SessionCfg.extra` plumbed from `--set`

**B. Live endpoint matrix in CI** — real ollama/ninfer per quirk.
Rejected for the gate: slow, nondeterministic; e2e-live already
covers "a real endpoint reaches Done" — the ladder's *classes* are
what need pinning.

**C. Unit-test `probe()` against a fake `post`** — seam the HTTP
call. Rejected: wiremock already gives real-HTTP fidelity for the
same effort; a second fake is duplicate surface.

## Recommendation

A — wiremock sequences pin every class; no new test infra.
