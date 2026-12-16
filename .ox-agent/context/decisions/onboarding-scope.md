# Decision: permission onboarding — `oxdive doctor` now; in-bar walkthrough deferred

Status: decided (WI-0015 ADR, 2026-12-16)

## Context

"TCC walkthrough" in the WI intent spans two surfaces: a CLI checker and a
first-run GUI checklist. The probes all exist (GrantStatus, OXDIVE_PROBE,
ComputerCaps); a new GPUI card is a UI feature, not a packaging concern.

## Decision

- IN scope: `oxdive doctor` subcommand — per-OS grant/cap checklist, deep-link
  remediation on macOS (`--open` launches the System Settings panes), signing-
  identity line, exit-coded for scripts. Plus a one-line hint in the bar when
  macOS critical grants are missing: "Run `oxdive doctor`".
- OUT (backlog item): the full in-bar walkthrough card — per-grant rows, live
  re-probe on focus, gating session start. It's a UI feature that deserves its
  own WI, not a packaging footnote.

## Consequences

- The WI delivers actionable onboarding on all three OSes for ~a day of work,
  instead of blocking on a new UI surface.
- The bar-hint is one status line — honest nudge without pretending to be the
  walkthrough.
