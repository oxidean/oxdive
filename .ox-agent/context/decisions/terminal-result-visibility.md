# ADR — terminal result visibility

## Status
Accepted — WI-0029.

## Decision
Before `status(Done)` on either terminal path (`Event::Done`,
in-batch `Action::Done`): fold the current batch into
`pending_results`, drain them, and `ui.chunk` each TurnResult's
summary rows (+ a perception-payload count note when `data` is
non-empty). No provider prompt post-Done — prompting a settling
session could re-drive it, and there is no next turn.

## Consequences
- Users see per-action outcomes for the terminal batch — previously
  silently dropped.
- `UiSink` unchanged; rows are plain text on every sink.
