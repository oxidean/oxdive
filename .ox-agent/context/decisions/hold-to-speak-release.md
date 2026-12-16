# Decision: ChordRelease for hold-flagged chords + optional whisper-rs

Status: accepted 2026-12-16 (WI-0026; refines `voice-pipeline-shape` —
the release-event deferral lands).

## Decision

- `InputEvent::ChordRelease(u32)` — emitted only for `Chord` specs
  marked `hold: true` when the trigger key OR any required modifier
  releases while the hold is active (any-part-release ends capture —
  a mod-slip must not leave the mic open). Sacred channel like
  `Chord` (blocking send). `ChordTracker` gains `active_hold` state.
- Mic chords (id 2) set `hold: true`; the bar's `ChordRelease(2)`
  maps to an explicit `mic_release` (End) — press+release = one
  utterance. The press=toggle path stays for single-press users.
- Portal `receive_deactivated` emits `ChordRelease(id)` — same
  semantics on the Wayland leg.
- `LocalWhisper` = `whisper-rs` OPTIONAL dep + `voice-local` feature;
  `OXDIVE_VOICE_WHISPER_MODEL` holds the ggml path. Without the
  feature, `OXDIVE_VOICE_ENGINE=whisper` errors with a rebuild hint.

## Rationale

- The substrate already carries `KeyRelease` — the ADR's deferral was
  about `InputEvent`, which now carries it for hold-flagged chords
  only (summon/Esc×2 unchanged).
- Optional dep keeps the C++ build cost opt-in — most users run the
  OpenAI-compatible endpoint.

## Rejected alternatives

- Trigger-only release → runaway capture on modifier slips.
- Hold-only mic → breaks documented toggle UX.
- Unconditional whisper-rs → whisper.cpp compile tax on every build.

## Risks accepted

- Hold chords on a press-only path (portal impl without deactivated
  stream) degrade to toggle behavior — same as today.
