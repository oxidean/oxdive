# Option analysis — session/update → Event mapping

ACP `session/update` notifications carry: agent_message_chunk,
agent_thought_chunk, tool_call (start/progress/done), plan updates,
user_message_chunk echo.

## A. Everything → Chunk (flatten)

All update kinds serialize to transcript text.

- Pros: dead simple.
- Cons: tool_call progress doubles as transcript spam; plan updates lose
  structure; Status never reflects the agent's real phase.

## B. Typed mapping — RECOMMENDED

- agent_message_chunk → `Event::Chunk` (transcript)
- agent_thought_chunk → `Event::Chunk` tagged `[thought]` (visible but
  marked — SkyDive keeps reasoning visible)
- tool_call start → `Event::Chunk("→ tool {name}")`; completion →
  outcome line (our MCP tools produce real activity)
- plan → `Event::Chunk` (rendered markdown list)
- prompt turn end (stop reason) → `Event::Status(Done|Listening)`
- errors → `Event::Error`

The bar's transcript view consumes Chunks uniformly; statuses drive the
session chrome. No new Event variants needed.

## C. New Event variants per update kind

Richer typing the UI could render specially.

- Cons: churns the Event enum + every UI sink for marginal gain; ACP
  update kinds are a superset we don't want to mirror forever.
