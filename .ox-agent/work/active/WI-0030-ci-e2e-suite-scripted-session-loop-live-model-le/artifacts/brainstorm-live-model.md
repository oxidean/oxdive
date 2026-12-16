# Option cluster — live-model leg

Goal: exercise the real probe → mode-classify → parse → execute path against
a real endpoint, the path the Ninfer smoke ran manually.

## A. GHA `services:` container `ollama/ollama` + `docker exec` pull (RECOMMENDED)
services run pre-job; `docker exec <svc> ollama pull <model>` then
`oxdive run` under xvfb with `OXDIVE_BASE_URL=http://localhost:11434/v1`.

- +: idiomatic GHA; service log capture free; health-checked startup
- -: model pull time on every run (~1-4 GB); cache via `actions/cache` on
  `/root/.ollama`? services can't mount cache — must pull each run
- Model: needs tool-calling. `qwen3:4b` (2.6 GB) is the smallest qwen3 with
  tools; smoke used a qwen3 family already. Probe will `tool_choice:
  "required"` → ollama supports it → real ToolCalls mode, not degraded JSON.

## B. `docker run -d` step instead of services
- +: works the same; volumes possible for model cache across steps
- -: no service health semantics; same pull cost

## C. Non-blocking gating (REQUIRED regardless of A/B)
LLM output is nondeterministic — a flaky model response must not block PRs.

- `continue-on-error: true` on a dedicated job, OR
- `if: github.event_name == 'schedule'` nightly workflow, OR
- label-gated (`e2e-live` label) on PRs
- Recommendation: separate job, `continue-on-error: true` — visible on every
  run, never blocking, reportable as annotation.

## Assert surface for the live leg
Keep it thin: session reaches `Done`, N actions executed, gate asked ≥0.
Never assert model correctness — only loop liveness + transport.
