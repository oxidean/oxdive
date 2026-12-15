# Option analysis — steer visibility + UX polish

How steered text appears in transcript + bar behaviors.

## Echo path

### Option A — UI echoes immediately on submit; provider echo ignored (RECOMMENDED)

Bar already does `user_submit(&text)` on launch — extend to
steer submits: the bar writes `> text` into the transcript instantly,
then the loop `steer()`s. If the provider also echoes the steer back
as a Chunk later, it's a *provider-visible* line — acceptable
duplication (it shows the agent received it), and compat treats steers
as real user turns so a second echo is semantically true.
- ✅ Immediate feedback; no round-trip lag.
- ❌ Possible visual double-up on providers that echo.

### Option B — only echo after `steer()` Ok

- ❌ Feels laggy; failures already surface via warn.

## Bar submit-while-running routing

`user_submit` while `session.is_some()` → `proxy_tx.try_send(text)`
(preferred over warn) — direct WI-10 scope. Full queue → warn.

## "Polish" line items worth doing now

- Steer during `paused` (takeover) — allowed, documented.
- Steer during gate review — allowed; provider sees it while the batch
  stays held.
- `Esc` single in bar = hide window (existing); `Esc`×2 substrate =
  halt (existing). No change.
- Console path (`oxdive run`): stdin stays the ask-channel; steer text
  on the console path is out of scope (bar owns steering UX).

## Recommendation

A — local echo on submit, tolerate provider re-echo.
