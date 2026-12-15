# Option analysis — how the mode is selected

## A. Launch-time flag only — RECOMMENDED for WI-7

`oxdive run --guide ...` and a `--guide` toggle on the bar prompt path
(e.g. `oxdive run --guide` / future bar affordance). `SessionMode` enum
{Guide, Do} threads RunCfg → SessionLoop.

- Pros: smallest honest slice; enum designed for later mid-session flip.
- Cons: user can't promote Guide→Do mid-flow (SkyDive can).

## B. Launch flag + mid-session steer flip

Steer text or a bar button flips `mode` on the live loop.

- Cons: mode is currently loop-internal state consumed at batch time; a live
  flip needs an Event variant + thread-safe cell shared with the loop, plus
  UI surface (WI-4's bar) and provider notification ("mode changed to Do —
  actuation now permitted"). Real surface area — WI-10 (session steering)
  is the natural owner.

## Decision

A now; design `SessionMode` as an enum in `oxdive-core` (not a bool) and store
it behind `AtomicU8`-equivalent or plain field — spec decides — so B lands
without contract churn. The bar affordance (`--guide` on prompt submit, e.g.
prefix `?` or a toggle) is a WI-7 stretch only if trivial.
