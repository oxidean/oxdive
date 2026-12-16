# Decision: agent cursor indicator — real-pointer-follow

Status: accepted 2026-12-15 (WI-0003 brainstorm).

## Decision

The agent's cursor indicator **follows the real OS pointer**: while the
executor is actuating, the overlay draws a distinct ring/badge at the
actuation target (which is where enigo has moved the real pointer). There
is no second, virtual cursor.

## Rationale

- Honesty: the real pointer IS the agent's pointer — enigo moves it. A
  virtual cursor would have to stay pixel-perfect synced or it lies about
  where the next click lands.
- No two-pointer ambiguity: the user must always be able to tell whose
  cursor clicks; two cursors on screen defeat that.
- Cheap: actuation targets already carry the coordinates — no extra
  listener strictly required (rdev mouse-moves may refine later).

## Rejected

- Virtual agent cursor — cosmetic SkyDive parity at the cost of a
  potentially lying indicator; SkyDive needs a distinct cursor because
  it's a remote agent without the user's pointer.
- Both — worst ambiguity.

## Risks

- Less visually distinctive than a roaming second cursor. Mitigation: the
  indicator persists for the actuation window, not a single frame; revisit
  if user testing shows the "agent is active" signal is too subtle.
