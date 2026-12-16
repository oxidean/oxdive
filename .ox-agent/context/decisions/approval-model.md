# Decision: session-scoped per-domain approval grants

Status: accepted 2026-12-15 (WI-0005 brainstorming).
Options analysis: `work/active/WI-0005-*/artifacts/brainstorm-approval-model.md`.

## Decision

- Consequential actions halt the batch until the user decides;
  **approve creates a session-scoped `Grant`** remembered by the gate.
- Grant key = `{action_class, app}` — `action_class` is the
  actuation-variant class (pointer / drag / scroll / type / key),
  `app` is the focused application identity from the latest
  observation's AX root (or `"*"` when no AX focus is known).
- Grants die with the session; no persistence in WI-0005.
- **Deny** drops the batch remainder and surfaces a `Denied` signal the
  session loop reports back to the provider as a steer.
- Grants stay narrow on purpose — there is no "always allow
  everything" grant class.

## Rationale

- Ask-once-only trains reflex-approval — a multi-step purchase flow is
  one user intent, not N prompts (SkyDive's single-ask model assumes
  providers batch conservatively; ours doesn't control batch shape).
- App-scoping keeps grants from becoming a global bypass: approving a
  click in a checkout dialog must not bless clicks everywhere.
- Persistence is a security surface (stale/writable grants) — it lands
  with session memory in WI-0010, not before.

## Rejected alternatives

- Ask-once only — dialog fatigue, the worst safety outcome.
- Persistent per-domain policy file — premature; no persistence layer
  exists yet.

## Risks accepted

- `"*"` app fallback on AX-less backends is broad (grant covers any
  app for that class) — bounded by action-class granularity and
  session lifetime; documented in spec.
