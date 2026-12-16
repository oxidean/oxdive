# ADR — AxNode.value string encoding

## Status
Accepted — WI-0022 brainstorm recommendation B.

## Decision
`AxNode.value` encodes AT-SPI Value as:
1. `text()` when non-empty (the screen-reader-facing human form).
2. Else `"{cur} [{min}-{max}]"` when bounds are retrievable.
3. Else `"{cur}"` alone.
Formatting lives in one pure fn over the four optional inputs.

## Consequences
- Models inherit the platform's own human representation when one
  exists; bounded widgets always carry their range, which actuation
  needs.
- 2-4 IPC on Value-implementing (already role-gated) nodes only.
- String contract preserved — no structured payload, no consumer
  parse burden.
