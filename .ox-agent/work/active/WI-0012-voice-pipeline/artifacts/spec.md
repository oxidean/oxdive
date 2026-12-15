# Spec — WI-0012: Voice pipeline (push-to-talk → STT → steer)

Push-to-talk voice input: capture PCM (cpal), transcribe (pluggable
`SttEngine`), deliver the transcript through the existing `steer_tx`
channel — voice is a second producer on the WI-0010 steer path, with a
`Chord(2)` mic toggle and a bar mic indicator.

ADRs: `voice-pipeline-shape`, `voice-transcript-delivery`.
Research: `context/research/skydive.md` (voice-first target surface).

## Contracts

### Contract 1 — `voice/` module (in `crates/oxdive/src/voice/`)

```rust
pub enum MicEvent { Begin, End }        // toggle produces Begin…End pairs
pub enum Transcript { Partial(String), Final(String) } // Final only in v1

pub trait SttEngine: Send {
    fn push(&mut self, pcm: &[f32]);                 // 16kHz mono f32
    fn next_transcript(&mut self) -> Option<Transcript>;
}

// capture.rs — cpal input stream → resample to 16k mono f32 →
// mpsc::Sender<Vec<f32>> (try_send, drop-oldest on full).
// stt.rs — SttEngine trait, OpenAiStt (POST {base}/audio/transcriptions
//          multipart per utterance; reuses api_key_env/base_url extras),
//          FakeStt (scripted transcripts for tests).
// ctrl.rs — VoiceController: consumes MicEvent + pcm frames, gates on
//          toggle state, feeds engine, emits Transcript on a receiver
//          the bar polls (like done_rx). Owns its thread; stop() joins.
```

- `voice.enabled` extra (default off — opt-in feature).
- `voice.engine` extra: `"openai"` (default) | `"whisper"` (stub →
  `Error::Unsupported("whisper engine not built")` until the dep lands —
  trait seam exists, impl is follow-up).
- `voice.ptt_chord` extra (default `2`) — the chord id the bar treats
  as mic toggle.

### Contract 2 — mic toggle routing (`ui/bar/shell.rs`)

- `RdevInputEvents`/`portal` chord spec adds id `2` (default
  `Ctrl+Alt+V`, count 1) where the bar's chords vec is built.
- `events_reader` match gains `InputEvent::Chord(2) =>
  shell.update(|s,cx| s.toggle_mic(cx))` BEFORE the session-forward
  arm — mic control is bar-owned, never forwarded into a session.
- `toggle_mic`: `MicEvent::Begin` on first press, `End` on second →
  `VoiceController`. BarState gains `mic_active: bool` + an indicator
  row ("🎙 listening…") while active.
- Disabled (`voice.enabled` falsy): Chord(2) is a no-op warn line.

### Contract 3 — transcript delivery

- Controller emits `Transcript::Final(t)` → bar's existing
  `submit_prompt(t)`: no session → `start_session(t)`; live session →
  `steer_tx.try_send` (Full/Closed semantics already correct — typed
  and voice steers share the warn paths).
- Voice-sourced rows get a `🎙` prefix in the bar transcript so they're
  distinguishable (journal inherits it via the loop's `> {t}` echo).
- `Transcript::Partial` exists in the enum but v1 never emits it —
  batch STT is final-only.

## Acceptance criteria

- [ ] 1. `Chord(2)` toggles capture: Begin→frames flow to engine,
       End→flush→`Final` transcript emitted; second Begin starts a new
       utterance. Tested with FakeStt + scripted frames (no real mic).
- [ ] 2. Final transcript → `submit_prompt` — pre-run starts a session;
       mid-run delivers `steer` (ScriptedSession journal).
- [ ] 3. Mic indicator row appears while capturing, clears on End;
       `🎙` prefix on voice transcript rows.
- [ ] 4. `voice.enabled` falsy → Chord(2) no-op warn; nothing spawns.
- [ ] 5. `OpenAiStt` posts `{base}/audio/transcriptions` multipart with
       bearer key from `api_key_env` (wiremock assertion).
- [ ] 6. Capture drops frames (not backpressure) when the channel is
       full — try_send + count.
- [ ] 7. Controller `stop()` joins the thread; bar exit doesn't leak it.
- [ ] 8. Full gate sweep: fmt, clippy `-D warnings`, workspace tests,
       deny, doc, oxdive-core windows check.

## Non-goals

- VAD/ambient listening (silero/webrtc) — `PttGate` seam only.
- Hold-to-speak — needs `InputEvent` release events (substrate change).
- Streaming/partial transcripts, TTS output, whisper impl (stub only),
  non-Linux capture backends.
