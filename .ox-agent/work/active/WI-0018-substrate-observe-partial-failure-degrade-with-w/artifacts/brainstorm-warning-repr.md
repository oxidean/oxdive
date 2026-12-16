# Brainstorm — warning representation

## Question

How do partial observe() failures become visible without losing the
channels that did succeed?

## Options

**A. `Observation.warnings: Vec<String>` (recommended)** — the
degraded channel's error lands as a string in the observation
itself. Two consumers get it for free: the loop (`ui.warn` →
`[warn]` line + journal) and every provider that serializes the
observation into the model payload — the blind-model-knows-it's-
blind property with zero provider changes.

*Pros:* one core field; ordering is trivially correct (warning
lives on the observation it degraded); model-side effect is real —
an informed model falls back to AX instead of hallucinating.
*Cons:* every `Observation` literal gains a field (impls + tests —
mechanical).

**B. Side-channel `Computer::last_warnings()`** — rejected: pairs
the warning to the wrong turn under interleaving, and providers
never see it.

**C. Keep `Result<Observation>` Err for hard failures only** —
rejected: "capture died but AX lives" IS partial success by the
spec's own lights; Err can never carry the surviving half.

## Recommendation

A — the struct's doc already says "optional channels reflect
capability"; `warnings` makes *failure* reflect too.
