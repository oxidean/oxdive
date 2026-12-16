# Decision: live-model leg is a non-blocking ollama service job

Status: accepted 2026-12-16 (WI-0030 brainstorming).

## Decision

A dedicated `e2e-live` job in `ci.yml` runs `ollama/ollama` as a GHA
service, pulls `qwen3:4b` (smallest tool-calling qwen3; same family as
the smoke), and drives the shipped `oxdive run` under xvfb. The job is
`continue-on-error: true` — LLM nondeterminism reports as an
annotation, never a PR block.

Assertions are thin: the session reaches `Done`, ≥1 action executes,
the probe classifies `tool_calls` mode (ollama supports
`tool_choice:"required"` — real ToolCalls path, not the JSON degrade
Ninfer forced).

## Rationale

- Exercises the exact probe → classify → parse → execute path the
  manual smoke ran, permanently.
- Model pull cost (~2.6 GB) is isolated to one job, cached by the
  runner only within the run.

## Rejected alternatives

- Blocking live leg — nondeterministic failures would gate PRs on
  model mood.
- Schedule-only — invisible during PR review; a broken provider path
  would rot silently.
