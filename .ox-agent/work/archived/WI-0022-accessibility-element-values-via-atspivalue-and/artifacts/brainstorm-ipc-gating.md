# Brainstorm — IPC cost gating for Value queries

## Problem
`walk` runs inside MAX_NODES + per-call IPC_TIMEOUT budget, ~5 calls
/node today. `ProxyExt::proxies()` costs +1 (`get_interfaces`) and a
full Value read costs +2-4 more on Value-implementing nodes.

## Options

### A. Interface-check every node (honest, uniform)
`proxies()` on every node; `value()` short-circuits when
`Interface::Value` absent. +1 IPC for every node, +2-4 for the few
that implement Value.
- + No misses — any role can implement Value (custom widgets do).
- − get_interfaces on ~every node in the budget is real latency
  (~1ms×n_nodes; at 400-node budgets this is the dominant new cost).

### B. Role gate — only value-likely roles
Predicate `value_likely(role)` on a small set: slider, progress-bar,
spin-button, scroll-bar, level-bar, plus entry/text-ish roles where
AT-SPI maps Value (many toolkits expose text entry current via Text
not Value — see encoding brainstorm).
- + Zero extra IPC for the common case (~98% of nodes skip outright).
- − Misses exotic Value implementers on unusual roles; the predicate
  becomes a maintained list.

### C. Hybrid: interface check only for role-likely nodes (chosen)
Role gate first (B's predicate), THEN `proxies().value()` for
interface confirmation — no blind IPC, no misses within the gate.
- + Bounded cost: get_interfaces only on role-likely nodes.
- + Interface check still authoritative — a spin-button that
  doesn't implement Value costs 1 call, not 4.
- − Same maintained predicate as B; exotic roles still missed —
  accepted, deepest-known coverage contract allows honest
  under-population vs latency blowout.

## Disagreement preserved
A vs C differs on tail coverage vs tail latency. Linux accessibility
trees are routinely 300-500 nodes; even +1 call/node is ~400ms worst
case against IPC_TIMEOUT=250ms×n serialization — C is the only option
that keeps worst-case walk latency flat.

## Recommendation
C — role-gated interface check. Predicate is pure + hermetically
testable; the gate list is the ADR surface.
