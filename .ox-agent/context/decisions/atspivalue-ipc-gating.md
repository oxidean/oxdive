# ADR — AtspiValue IPC gating strategy

## Status
Accepted — WI-0022 brainstorm recommendation C.

## Context
`walk` runs inside MAX_NODES + per-call IPC_TIMEOUT budget. A uniform
`get_interfaces` adds ~1 serialized IPC per node (~300-500 nodes
typical), inflating worst-case tree latency by hundreds of ms.

## Decision
Gate Value queries by a role predicate first
(`value_likely(role)`), then confirm via `Proxies::value()` which
short-circuits on `Interface::Value` absence. No blind IPC; no misses
inside the gate.

## Consequences
- The gate set is a maintained list (slider, progress-bar,
  spin-button, scroll-bar, level-bar, entry, password-text,
  combo-box, rating) — exotic Value implementers on other roles are
  missed; accepted vs latency blowout.
- `value_likely` is pure → hermetically testable.
- Worst-case extra IPC: +1 (get_interfaces) on gated roles without
  Value, +4 on Value implementers — bounded by node budget anyway.
