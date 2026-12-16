# Option cluster — pointer_pos() on macOS

## Option A: enigo `location()` (same as windows arm)
enigo::location() is already proven on the windows leg — same API,
same Settings::default() construction. Zero new imports; the windows
arm can be widened to `#[cfg(any(windows, target_os = "macos"))]` or
duplicated for clarity. enigo on macOS wraps CGEventGetLocation.
+ minimal diff, one pattern across legs
- the query rides the same enigo instance path as the actuation
  (shared-bug surface the xdotool arm was avoiding on linux)
## Option B: core-graphics `CGEventGetLocation` direct
core-graphics is already a macos dep (CGEventTap probe in rdev_events).
A direct CG call is a second code path from enigo's — mirroring the
xdotool "out-of-band probe" principle.
+ independent of the enigo write path (no shared bug)
+ dep already present
~ small unsafe extern surface
## Recommendation: B — consistency with the linux probe-out-of-band
principle; dep already in the tree.
