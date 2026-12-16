# Brainstorm — how terminal results surface

## Options

### A. Provider results prompt post-Done — rejected
`session.prompt(results:…)` after Done risks re-driving a settled
session; there is no next turn to consume results. Wire honesty.

### B. User-visible flush before status (chosen)
On both terminal paths: push the current batch's `acc.into_result()`
into `pending_results`, drain `pending_results` — `ui.chunk` each
TurnResult's summary rows (+ `data` count note when non-empty) —
then chunk the Done summary + status. Users see every outcome line
before [status] Done.
- + Zero protocol risk; matches "never silent" spirit user-side.
- + One seam: `flush_terminal(&mut self, acc)` shared by both sites.

### C. Fold rows into the Done summary string
- − Mangles the provider's own summary; rows and summary are
  distinct content.

## Data payloads
`OutcomeData` (frames/points/text) are provider-bound structures —
user-side surface is a count note ("2 perception result(s) returned"),
not payload dumping.

## Non-consequential batches that end with Done
When `acc.parts` is empty and pending_results empty — nothing to
flush; current behavior preserved.
