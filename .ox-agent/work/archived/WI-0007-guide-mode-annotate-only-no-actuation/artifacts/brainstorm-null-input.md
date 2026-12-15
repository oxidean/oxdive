# Option analysis — Guide mode where no input leg exists

## Context

`ComputerCaps.input == false` today means Do mode can't actuate (wlroots
Wayland without portal global-shortcuts, headless-ish sessions). Currently
`oxdive run` degrades or refuses based on caps.

## A. Guide permits input-less sessions — RECOMMENDED

When `mode == Guide`, `SessionLoop::new`/launch no longer requires the input
leg: `act()` is unreachable by construction, so `caps.input == false` is not
a defect. Status line communicates "Guide — describing only".

- Pros: real coverage win — Guide works on wlroots today, where Do waits
  for WI-13's virtual-input leg; honest use of the caps taxonomy.
- Cons: must ensure the caps check happens *after* mode is known (ordering);
  a Guide session on input-less Wayland that flips to Do later must re-check
  (moot for WI-7's launch-time mode).

## B. Keep input requirement uniform

Simpler, but throws away the coverage win for no safety benefit — the
filter already guarantees non-actuation.
