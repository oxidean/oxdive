# Brainstorm — unknown-identity semantics

## Problem
`focused_app()` returns `None` (leg unsupported, query failed, empty
desktop). What does the loop pass `GateRunner::process`?

## Options

### A. Pass `"*"` — the documented unknown sentinel (chosen)
Gate semantics already special-case `"*"` as an app: a `"*"` identity
can only match `"*"` grants, and `approve` stores under `"*"`.
- + Uses the documented contract as written — `"*"` IS unknown.
- − One approval in an unknown-focus state grants class+`*` for the
  REST OF THE SESSION, matching every subsequent app → broader than
  intended (privilege-escalation-shaped footgun).

### B. `"*"` for decide, but never grant `*`
Decide path: unknown identity → pass `"*"` so existing `*` grants
(none can be created post-fix) match. Approve path: when identity is
`None`, grant under a per-occurrence token that can never recur —
effectively "this one action only, no durable grant".
- + No ambient `*` grants can ever be minted; each unknown-focus
  approval approves exactly the reviewed action's class once.
- + Unknown-focus approve in B is SAFER than today's behavior
  (today's "desktop" grants DO leak globally — all decisions share
  the one bucket).

### C. Block grants entirely when identity unknown
Refuse to approve — review can only deny.
- − Breaks the whole flow on legs/sessions without identity —
  regression vs today where approvals work (in the global bucket).

## Recommendation
B — `decide_for(action, "*")` on unknown, `approve` under a
never-matching nonce (or skip the grant insert entirely — the
approved action still executes once via `run_approved`, which is
grant-independent). Skipping the insert is simplest and honest:
unknown focus ⇒ approval applies once, no durable grant.

## Effect
Every leg's honest degrade is also strictly safer than today —
no more ambient global bucket.
