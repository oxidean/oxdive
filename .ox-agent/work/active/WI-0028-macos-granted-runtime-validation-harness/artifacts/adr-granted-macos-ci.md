# ADR: granted-macOS CI — workflow_dispatch-only self-hosted job

## Decision
`ci.yml` gains a `granted-macos-e2e` job gated on
`github.event_name == 'workflow_dispatch'` with
`runs-on: [self-hosted, macOS]`. It runs granted-check.sh on a runner
Jesse enrolls later.

## Rationale
Dispatch-only means it can never flake normal PR CI, and the wiring
is reviewed and waiting when hardware appears. Auto-trigger variants
would queue-and-block PRs forever without a runner.

## Consequences
- Triggering the dispatch before a runner exists leaves a pending
  run — documented in the job comment.
- Runner enrollment stays a user ops task (labels: self-hosted,
  macOS; TCC grants pre-configured on the runner's user session).
