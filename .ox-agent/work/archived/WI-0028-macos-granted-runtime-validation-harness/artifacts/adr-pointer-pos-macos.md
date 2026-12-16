# ADR: pointer_pos() on macOS — CGEventGetLocation via core-graphics

## Decision
`pointer_pos()` gains a macOS arm using `CGEventGetLocation` through
the existing `core-graphics` dependency (already used for the
CGEventTap probe in rdev_events).

## Rationale
The linux arm deliberately probes pointer state out-of-process
(xdotool) so the read path can't share a bug with the write path.
A direct CG call keeps that independence on macOS; enigo `location()`
would route the query through the same enigo instance that performs
the moves (windows arm accepted that trade-off where no second lib
was handy — here core-graphics is already in the tree).

## Consequences
- Small unsafe extern surface, single call.
- windows arm stays enigo (consistency there is fine).
