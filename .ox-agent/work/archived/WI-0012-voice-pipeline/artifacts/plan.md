# Implementation plan — WI-0012

Spec: `artifacts/spec.md`. ADRs: `voice-pipeline-shape`,
`voice-transcript-delivery`. Three stages — module first (testable in
isolation), then bar wiring, then gates.

## S1 — `voice/` module core

- `voice/mod.rs`: `MicEvent`, `Transcript`, `SttEngine` trait, module
  docs; `mod voice;` in main.rs.
- `voice/capture.rs`: `start_capture(tx)` — cpal default input →
  resample 16k mono f32 → `try_send` (drop-oldest); returns a
  `CaptureHandle` (drop stops the stream). Config-env seam for tests:
  `push_frames` fn is pure — tests feed Vec<f32> without cpal.
- `voice/stt.rs`: `OpenAiStt` (POST `{base}/audio/transcriptions`,
  multipart wav field `file`, bearer `api_key_env` read at call time —
  lazy like devin-cloud); `FakeStt { scripted: VecDeque<Transcript> }`.
- `voice/ctrl.rs`: `VoiceController` — thread loop: select on
  mic_rx/pcm_rx; gate toggles capture feed; on End, engine emits Final
  → transcript_tx. `stop()` joins.
- Tests: gate Begin→frames→End→Final; toggle-off drops frames;
  FakeStt transcripts arrive in order; no real audio device needed.
- Gate: `cargo test -p oxdive voice` green.

## S2 — bar wiring + indicator

- Chord spec id=2 (`Ctrl+Alt+V`, count 1) where bar chords are built
  (x11.rs/portal.rs chords vec — verify which list the bar's events
  leg uses).
- `events_reader`: `Chord(2)` arm → `toggle_mic` before session-forward.
- `BarState`: `mic_active` flag + indicator row; 🎙 prefix on
  voice-sourced transcript rows (transcript channel polled alongside
  done_rx in the same watcher or a sibling spawn).
- `toggle_mic` → `VoiceController::mic_event(Begin|End)`;
  disabled → warn line.
- shell_cfg: `voice.enabled`/`voice.engine` extras pass-through.
- Tests: toggle_mic state flips; transcript→submit_prompt routing
  (start vs steer); disabled warn.

## S3 — integration + gates

- Full sweep: fmt, clippy `-D warnings`, workspace tests, deny, doc,
  windows-core check.
- wiremock: OpenAiStt multipart body assertion.
- Commit `feat: WI-0012 …`.

## Deviations

- `PttGate` trait may collapse to inline toggle state in
  VoiceController if a trait adds no value in v1 — keep the MicEvent
  seam regardless.
- Bar transcript polling may fold into the done-watcher spawn rather
  than a new task — decide at write time.
