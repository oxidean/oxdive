# Decision: overlay availability — degrade, never gate

Status: accepted 2026-12-15 (WI-0003 brainstorm).

## Decision

`run` probes display usability at startup. With no usable display (headless
CI, server), the session keeps `NullOverlay`, logs one downgrade line, and
surfaces `overlay: false` in session status so providers aren't misled.
Annotate ops still return `Ok` — they are fire-and-forget by contract.

## Rationale

- The `Overlay` trait's `Result<()>` covers enqueue failure only; annotation
  is progressive enhancement, not a task gate — substrate + loop are fully
  functional headless.
- Providers deserve the signal: `overlay: false` tells a model not to bother
  emitting `Annotate` (it can, they'll just no-op).

## Rejected

- Hard fail without display — punishes headless/server runs for a cosmetic
  surface.
- Queue-and-wait for a display to appear — complexity for a rare transition
  over ephemeral annotations.

## Risks

- A provider could over-emit `Annotate` unaware ops drop; mitigated by the
  `overlay: false` status flag reaching the session/UX surface.
