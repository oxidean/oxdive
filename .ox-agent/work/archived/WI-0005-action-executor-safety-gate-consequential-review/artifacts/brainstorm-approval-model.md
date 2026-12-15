# Brainstorm: approval model — what does "approve" mean?

SkyDive: pauses + asks before consequential (send/delete/share). PLAN.md
adds "per-domain policy rules".

## Options

**A. Ask-once only** — every consequential action halts the batch for an
explicit approve/deny. No memory.
- + Simplest, most conservative, zero policy surface.
- − Death by dialog: a provider batching
  `type_password`→`click_signin`→`click_confirm` = 3 prompts for one
  user intent. Teaches users to reflex-approve — the worst safety
  outcome.

**B. Session-scoped per-domain grants** — approve once, remembered for
the session keyed by a *grant domain*.
- + Matches intent: "yes, complete this purchase flow" covers the
  follow-ups.
- + Domain is cheap to define: `(action class, destination)` where
  destination = focused app's AX bundle-id/name or "any".
- − Session grants are a footgun if domains are too broad
  ("always click" = gate off). Domains must stay narrow.

**C. Persistent policy file** — grants saved across sessions
(per-domain rules on disk).
- + Power-user ergonomics.
- − Persistence = a security surface (stale grants, writable policy);
  premature before sessions/persistence exist (WI-0010).

## Recommendation

**B** — `Gate` holds a `HashSet<Grant>` for the session; grant =
`{action_class, app}` where app = focused-app identifier from the
latest observation's AX root (or `"*"` when unknown). Deny → batch
remainder is dropped + provider gets a `Denied` signal to steer.
Persistent policy file deferred to WI-0010 (session memory).
