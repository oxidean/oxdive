# Decision: SessionMode is a launch-time core enum

Status: accepted 2026-12-15 (WI-0007 brainstorming).
Analysis: `work/active/WI-0007-*/artifacts/brainstorm-mode-surface.md`.

## Decision

`SessionMode { Do, Guide }` lives in `oxdive-core` as a `Copy` enum
(default `Do`). `RunCfg` gains `mode: SessionMode`; `SessionLoop::new`
takes it and holds it as an immutable field for the session's lifetime.

Selection surface in WI-7 is **launch-time only**: `oxdive run --guide`
CLI flag. The bar prompt path may add a `?`-prefix or affordance only if
it lands trivially; otherwise it is explicitly out of scope.

## Rationale

The enum (not a bool) keeps the contract open for a mid-session flip —
a future `Event::SetMode` riding the existing steer channel flips the
field without signature churn. WI-10 (session steering/memory) owns
that surface.

## Rejected

- Mid-session flip in WI-7: needs a new Event variant, a shared mutable
  cell, bar UI, and provider notification — real surface area that belongs
  to steering work.
- Bool flag: a future third mode or live toggle would churn every call
  site for no saving today.

## Risks

- An immutable field means a flip requires mutability later — accepted;
  the enum boundary is the part worth paying for now.
