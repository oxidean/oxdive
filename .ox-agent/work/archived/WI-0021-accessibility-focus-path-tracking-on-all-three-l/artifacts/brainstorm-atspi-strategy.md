# Brainstorm — AT-SPI focus query strategy

AT-SPI focus lives in `StateSet`s (`get_state_set()` → `StateType::Focused`,
`StateType::Active`). The tree walk visits ~hundreds of nodes; per-node
state calls would add that many IPC round trips.

## Option A — two-tier query (recommended)

1. **App tier**: `get_state_set()` on each depth-1 app node (≈ number of
   running apps, tens not hundreds) → the app with `STATE_ACTIVE` (or
   containing it) is the focused app → first path segment.
2. **Element tier**: `CollectionProxy::get_matches*` on the *active app
   only* with a state match-rule for `STATE_FOCUSED` → one IPC call →
   `get_parent` chain up to the app root → remaining segments.

Bounded cost: ~n_apps + 2 IPC calls regardless of tree size.

## Option B — collection match on registry root

One `get_matches` on the desktop root for `STATE_FOCUSED`, parent-walk to
root. Fewer calls than A's app scan, but `get_matches` on the whole
registry traverses every app server-side — latency out of our control,
and several apps' registry implementations cap match counts.

## Option C — fold state reads into the walk

`get_state_set()` alongside `get_role_name()`/`name()` inside `walk()`,
mark `STATE_FOCUSED` nodes as encountered.

- Simplest code — no second pass.
- ~1 extra IPC × every visited node: the exact cost discovery flagged.
  With `IPC_TIMEOUT = 250ms`, one slow app already eats budget; doubling
  per-node calls halves effective tree coverage.

## Option D — focus events, not queries

Subscribe to `object:state-changed:focused` events; cache last-seen focus.

- Correct long-term answer for *tracking*, but a snapshot API
  (`tree()`) must still point-query on first call — events can't answer
  "what's focused *now*". Event subscription is a separate WI (live
  focus-change events), not this one.

## Resolution direction

**A** — bounded, mostly-parallel IPC; degrades tier-by-tier (element miss
still reports app focus).
