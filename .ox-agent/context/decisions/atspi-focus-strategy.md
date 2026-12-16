# Decision: AT-SPI focus uses a two-tier state query

Status: accepted 2026-12-16 (WI-0021 brainstorming).

## Decision

AT-SPI focus resolves in two bounded tiers inside `tree()`:

1. **App tier** — `get_state_set()` on each depth-1 app node
   (~n_apps IPC calls); the app reporting `StateType::Active` (or
   containing it) supplies the first path segment.
2. **Element tier** — `CollectionProxy::get_matches*` scoped to the
   active app with a `STATE_FOCUSED` match-rule (one IPC call);
   `get_parent` chain up to the app root supplies remaining segments.

## Rationale

- Total IPC ≈ n_apps + 2 regardless of tree size — vs per-node state
  calls which would double every walk's IPC and halve effective
  `MAX_NODES` coverage under `IPC_TIMEOUT`.
- Tiers degrade independently: an element-tier miss still reports the
  focused app.

## Rejected

- Per-node `get_state_set` folded into `walk()` — the cost trap
  discovery flagged.
- Registry-root collection match — server-side traversal across all
  apps, latency and match caps out of our control.
- Focus-event subscription — can't answer point-in-time `tree()`;
  separate concern (live focus events).

## Risks

- `STATE_ACTIVE` semantics vary slightly across toolkits (set on the
  active *window*, not the app root on some stacks) — fall back to the
  app whose subtree contains the focused element when the tier-1 scan
  comes up empty.
