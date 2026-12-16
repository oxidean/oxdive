---
date: 2026-12-16
status: accepted
---

# ADR: voice pipeline shape — pluggable STT, push-to-talk-toggle gate

## Context

WI-0012 adds voice input. The Skydive target is voice-first ambient
listening; our constraint set differs: provider-agnostic (no audio on
the `Session` trait), privacy-choosable (local option), no-GPU dev
boxes, and a press-only chord tracker (`ChordTracker::feed` fires on
`KeyPress` — there are no key-release input events).

## Decision

1. **`SttEngine` trait, two impls.** `push(&[f32])` + poll
   `next_transcript() -> Option<Transcript>` (partial|final). Ship
   `OpenAiStt` (batch POST `/audio/transcriptions` per utterance —
   reuses the compat provider's key/base_url, no new env config) first;
   `LocalWhisper` (whisper-rs) behind `voice.engine="whisper"` +
   `voice.whisper_model` for offline/privacy. FakeStt for tests.
2. **Toggle endpointing, not hold.** `Chord(2)` press toggles capture
   on/off (press=begin, press=end) because chords are press-only. A
   `PttGate` trait isolates this — `VadGate` (silero/webrtc-vad) or
   real hold-to-speak (once `InputEvent` carries release) can replace
   it without touching capture/STT.
3. **`voice/` module in the bar process.** `capture.rs` (cpal stream →
   resample 16k mono f32 → mpsc, drop-oldest on full), `stt.rs`
   (trait+impls), `ctrl.rs` (MicEvent→capture→stt→transcript events).
   The bar polls a transcript channel exactly like `done_rx`. No IPC,
   no sidecar.

## Consequences

- +dep: none new for OpenAiStt path (reqwest already in); whisper-rs
  is opt-in and brings its own gate discussion when added.
- Mic audio leaves the box under OpenAiStt — documented; whisper is
  the answer for the privacy complaint Skydive caught.
- Toggle UX: one extra press vs hold-to-speak — accepted to avoid a
  substrate InputEvent change in this WI.
- Batch (non-streaming) STT → final transcripts only, ~1-2s lag per
  utterance. Partial/streaming transcripts are a follow-up if needed.
