# Option cluster — CI wiring for a granted runner

## Option A: `workflow_dispatch`-only job on label `granted-macos`
A dedicated `granted-macos-e2e` job: `runs-on: [self-hosted, macOS]` +
`if: github.event_name == 'workflow_dispatch'`. Never auto-runs;
queued runs sit pending until Jesse enrolls a self-hosted runner.
+ zero disruption today; the wiring is reviewed and waiting when
  hardware appears
+ dispatch-only = cannot flake normal PR CI
- permanently pending runs look odd if triggered without a runner —
  document "do not dispatch until a runner exists"
## Option B: no CI — script + docs only
+ simplest
- once a runner exists, someone must write the job anyway; the
  dispatch job costs ~30 lines now
## Recommendation: A, dispatch-gated.
