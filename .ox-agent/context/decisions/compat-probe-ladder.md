# Decision: probe() becomes a classified retry ladder

Status: accepted 2026-12-16 (WI-0017 brainstorming).

## Decision

The tool-mode probe keeps its one-shot-before-first-turn shape but
gains a classified retry ladder inside `probe()`:

1. Attempt with `tool_choice: "required"` (unchanged first request).
2. **400-class response** → retry the identical request with
   `tool_choice` absent. Success with tool_calls classifies normally —
   the endpoint supports tools but can't parse the `required` enum
   (Ninfer, older ollama, several LiteLLM routes).
3. **Transport error or 5xx** → bounded retry (attempts at 0s/2s/5s)
   covering model-load windows before degrading.
4. Content-only replies through the full ladder → honest `JsonPrompt`.

## Why

Both observed degrades (Ninfer's 400 on `required`, ollama's
cold-load transient in CI) are endpoint quirks, not absent tool
support — the ladder classifies the *kind* of failure instead of
treating all failures as "no tools". Optimistic-mode (burns a real
user turn) and mid-session upgrade (mixed wire dialects in history)
were rejected — see `artifacts/brainstorm-probe-ladder.md`.

## Consequence

`probe()` returns `(Mode, ProbeReason)` — the reason rides the
`mode:` chunk so a degrade is self-explanatory, and feeds tests that
pin each failure class via wiremock sequences.
