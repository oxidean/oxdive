# Brainstorm — degrade observability

## Question

Today `mode: JsonPrompt` is all the user sees. Should the chunk carry
the reason the session degraded?

## Options

**A. Reason suffix in the mode chunk (recommended)** — e.g.
`mode: JsonPrompt (endpoint rejected tool_choice)` /
`mode: JsonPrompt (probe unreachable after 3 tries)` /
`mode: JsonPrompt (model answered in prose)`.
Cheap: the ladder already distinguishes classes internally; format
once at emit. No schema change — the chunk is free text.

**B. Structured status variant** — new `SessionStatus`/`Event` kind
for degraded mode. Rejected: Event taxonomy churn for one line of
text; UI already renders chunks verbatim.

**C. Silent** — keep `mode: JsonPrompt` bare. Rejected: the smoke
test's whole finding was that degrade is invisible until output
quality drops.

## Recommendation

A — reason suffix. Observability was the finding's core; the ladder
produces the reason for free.
