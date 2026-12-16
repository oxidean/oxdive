# Decision: observe() degrades ride `Observation.warnings`

Status: accepted 2026-12-16 (WI-0018 brainstorming).

## Decision

`Observation` gains `warnings: Vec<String>`. Every partial failure
in `observe()` — frame capture error, AX tree error, ungranted leg —
lands a warning string instead of propagating (`?`) or disappearing
(`.ok()`). `Err` survives only when every requested channel failed.

## Why

The WSLg smoke showed the failure is twice-invisible: the `?` kill
dropped the surviving AX tree, and `.ok()` in the loop erased the
error itself. Warnings inside the observation fix both: the loop
`ui.warn()`s them (user-visible + journaled), and provider
serialization carries them to the model for free — a blind model
knows it's blind and falls back to AX rather than hallucinating.

## Consequence

- All `Computer` impls (linux/windows/macos/fake) build warnings;
  all `Observation` literals gain the field.
- `SessionLoop` keeps `last_warnings` and warns only on set-change
  (dead-leg spam collapses to one line; recovery signals).
- macOS's spec-contract-2 grant-context error downgrades to a
  warning when `hint.ax` also survives — Err only when `frame` is
  the sole requested channel.
