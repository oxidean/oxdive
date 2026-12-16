# WI-0029 plan — terminal result visibility

## S1 — flush_terminal + call sites (session.rs)
`flush_terminal(&mut self, acc: TurnAcc)`: push non-empty acc →
drain pending_results chunking summary rows + data count-note →
caller chunks summary + status. Wire at :367 (acc=TurnAcc::default())
and :616 (real acc).

## S2 — tests
Done-with-actuations flushes rows; Event::Done drains pending;
empty Done unchanged; data count-note. All via ScriptedUi chunks.

## S3 — gates
