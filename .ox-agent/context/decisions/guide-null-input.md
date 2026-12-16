# Decision: guide mode permits input-less sessions

Status: accepted 2026-12-15 (WI-0007 brainstorming).
Analysis: `work/active/WI-0007-*/artifacts/brainstorm-null-input.md`.

## Decision

When `mode == Guide`, the session-launch capability check does **not**
require `ComputerCaps.input`. The loop filter already guarantees `act()`
is unreachable, so an absent input leg is not a defect. Status surfaces
communicate "Guide — describing only".

Ordering constraint: the caps check happens after `SessionMode` is known.

## Rationale

Real coverage win at zero safety cost — Guide works today on wlroots
Wayland and portal-minimal sessions where Do must wait for an input leg.
The caps taxonomy exists to express exactly this.

## Rejected

- Uniform input requirement: discards the coverage win for no benefit.

## Risks

- A future mid-session Guide→Do flip must re-run the input check before
  enabling actuation — recorded as a constraint on the WI-10 surface.
