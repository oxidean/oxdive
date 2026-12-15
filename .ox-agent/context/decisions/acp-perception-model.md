# Decision: ACP perception is pull-model via MCP tools

Status: accepted 2026-12-15 (WI-0008 brainstorming).
Analysis: `work/active/WI-0008-*/artifacts/brainstorm-prompt-shape.md`.

## Decision

`Prompt.text` maps to one text content block in `session/prompt`.
`Prompt.observation` and `Prompt.results` are **dropped** — ACP has no
wire for them and the agent pulls screen context through the MCP
`screenshot`/`ax_tree` tools on demand.

Tool descriptions carry the pull contract: the screenshot tool's
description tells the agent to call it to see the screen; `ax_tree`
returns a bounded digest.

## Rationale

Pull is honest — frames are stale by the next turn anyway, the agent
decides when perception is worth a round trip, and nothing needs
provider-specific heuristics.

## Rejected

- AX summary preamble: stale-on-arrival, budget work for marginal gain —
  a later `--set acp_seed_context=ax` can add it.
- Image content blocks per turn: duplicates the screenshot tool, real
  token cost.

## Risks

- A lazy agent may never screenshot — mitigated by tool descriptions
  and, if needed later, the seed-context knob.
