# Decision: session/update → Event mapping is typed onto existing variants

Status: accepted 2026-12-15 (WI-0008 brainstorming).
Analysis: `work/active/WI-0008-*/artifacts/brainstorm-update-mapping.md`.

## Decision

No new `Event` variants. Mapping:

- `agent_message_chunk` → `Event::Chunk`
- `agent_thought_chunk` → `Event::Chunk` prefixed `[thought] `
- `tool_call` lifecycle → `Event::Chunk` ("→ {name}" / outcome line)
- `plan` → `Event::Chunk` (markdown list)
- `session/request_permission` → the existing permission path
  (`Event::Permission` → UI review → respond selected option id)
- prompt-turn end → `Event::Status` (Done on stop_reason=end_turn,
  Listening on awaiting next prompt)
- protocol/agent errors → `Event::Error`

## Rationale

The bar consumes `Chunk` uniformly and `Status` drives chrome — the
existing enum covers the surface. Mirroring ACP's update taxonomy into
our enum couples us to a superset we don't own.

## Rejected

- Flatten-all-to-Chunk: loses phase + makes tool progress unreadable.
- New variants per kind: enum churn for marginal UI gain.

## Risks

- Thought-chunk tagging is a convention, not structure — acceptable.
