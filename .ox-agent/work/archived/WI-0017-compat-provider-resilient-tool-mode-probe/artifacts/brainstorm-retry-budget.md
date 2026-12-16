# Brainstorm — transient retry budget

## Question

Transport errors and 5xx (model loading, cold pull) deserve retries —
but `start()` is on the user's critical path. How long may the probe
block?

## Options

**A. Fixed small budget, 3 tries (recommended)** — attempts at
0s/2s/5s (≈7s worst case added latency). Covers fast model loads and
flaky connects; a model that needs 30s+ to load gets one JsonPrompt
session — acceptable since the user can retry or pin `--set
tool_mode=toolcalls`.

**B. Generous budget, ~30-45s** — matches observed Ninfer/ollama cold
windows. Rejected: a dead endpoint makes the user stare at nothing
for 45s before a degraded session — worse than degrading fast.

**C. No retry** — degrade immediately on transport error (status
quo). Rejected: cold-start degrade is one of the two observed
failures.

## Constraint

Total probe worst-case stays bounded and announced: while retrying,
emit `mode: probing…` so a slow start is visible, not silent.

## Recommendation

A — ~7s worst case, plus the `mode: probing…` chunk so the wait is
legible.
