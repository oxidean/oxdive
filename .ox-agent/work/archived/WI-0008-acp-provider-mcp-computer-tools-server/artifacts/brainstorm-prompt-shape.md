# Option analysis — Prompt → session/prompt content

## A. Text-only — RECOMMENDED

`Prompt.text` maps to a single text content block; `observation` and
`results` are dropped (no wire form).

- Pros: honest mapping; the agent pulls screen context via our
  `screenshot`/`ax_tree` MCP tools when it needs it — pull model, not
  push; works against every agent without heuristics.
- Cons: agent must know to call screenshot first — mitigated by the
  MCP server's tool descriptions + the session's initial context.

## B. Text + AX summary preamble

First prompt prepends a compact AX-tree digest so the agent starts
grounded.

- Pros: zero-round-trip grounding for task planning.
- Cons: AX trees are large — needs budget/serialization work; stale by
  the time the agent acts anyway (it must re-pull). Deferred — a later
  `--set acp_seed_context=ax` knob can add it cheaply.

## C. Image content blocks for frames

ACP supports image content in prompts.

- Cons: per-turn frame pushing duplicates the screenshot tool's job;
  token cost per turn is real; keep it pull-based.
