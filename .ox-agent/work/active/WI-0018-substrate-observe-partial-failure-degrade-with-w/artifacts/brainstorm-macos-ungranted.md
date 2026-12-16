# Brainstorm — macOS ungranted-capture case

## Question

macOS spec contract 2 intentionally `Err`s with grant context when
`hint.frame` is set but the capture leg is absent. With warnings,
what survives?

## Options

**A. Warning when other channels requested, Err when frame-only
(recommended)** — if `hint.ax` is also set, ungranted capture becomes
`warnings["frame unavailable — Screen Recording not granted…"]` and
ax+displays still return (the contract's loudness preserved, the
AX no longer sacrificed). If `hint.frame` is the ONLY requested
channel, keep `Err(Unsupported)` — there's nothing else to return
and the caller needs a failure.

*Pros:* keeps spec contract 2's spirit (grant-context loudness)
while honoring this WI's rule (don't drop working channels).
*Cons:* two behaviors by hint shape — but the shape is the honest
signal of whether a partial observation has meaning.

**B. Always warning, never Err** — rejected: a frame-only observe
returning an all-None Observation pushes failure detection onto
every caller.

**C. Always Err** — rejected: that's today's bug.

## Recommendation

A — Err iff every requested channel failed or is unavailable;
warnings otherwise. Same rule for Linux/Windows symmetrically
(they just don't hit the ungranted-leg path today).
