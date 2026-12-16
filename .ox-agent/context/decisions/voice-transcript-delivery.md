---
date: 2026-12-16
status: accepted
---

# ADR: voice transcripts ride the steer channel

## Context

WI-0010 shipped `SessionInput.texts` — a `mpsc::Receiver<String>`
drained by the loop's steer arm (FIFO, alive during held review and
takeover pause, journaled as `> {t}`). Voice needs a transcript→session
path. Options: a new voice-specific channel, or reuse.

## Decision

**Transcripts feed `steer_tx` — the same channel as typed steers.**
The voice controller is a second producer; `submit_prompt`'s existing
semantics apply unchanged:

- pre-run (no session) → `start_session(text)` — voice dictates the task.
- mid-run → `session.steer(text)` — barge-in redirect.
- held review / paused → queues in the bounded channel, delivers after.
- journal → the loop's `> {t}` echo captures voice steers in memory
  (WI-0010) for free.

`Chord(2)` = mic toggle (third chord spec — substrate config adds the
spec, tracker unchanged); the bar shows a mic indicator row while
capturing and a `🎙` glyph prefix on voice-sourced transcript lines so
voice input is distinguishable in transcript+journal.

## Consequences

- Zero `SessionLoop`/`Session` changes — the whole feature is
  producer-side + a chord spec + bar indicator.
- Full queue → same `try_send` warn path; voice transcripts get the
  same "queue full" treatment (could later add a distinct voice warn).
- `InputEvent::Chord(2)` reaches the loop's select arm as `Chord(_) =>
  {}` — the bar (not the loop) consumes it via its own input leg; the
  chord spec is added where the bar's proxy channel is built
  (bar owns its substrate legs per bar-shell-topology).
