# Discovery — WI-0012 voice pipeline

## Scope anchor

PLAN row: "Voice pipeline | deps WI-6 | `cpal` + provider STT/audio vs
local whisper; barge-in". Skydive research (`context/research/skydive.md`)
defines the target surface: voice-first input alongside typing, `⌘D`-style
toggle, barge-in ("keep talking/typing to redirect" — steering), and
metered background listening.

## What exists

- `cpal = "0.18"` is already in `crates/oxdive/Cargo.toml` (currently an
  unused-dep warning — reserved for this WI).
- Steer transport exists (WI-0010): `SessionInput.texts` — a voice
  transcript can ride the same `String` channel into `session.steer()`
  with zero loop changes. Voice = a second producer on the steer channel.
- `SessionHandle` in `ui/bar/shell.rs` owns `steer_tx` — bar-side mic
  toggle submits transcripts through the same path as typed steers.
- Input events leg (`InputEvent::Activity`, `Chord`) — user typing/mouse
  activity already pauses the agent (takeover). Voice barge-in is a
  transcript→steer, not a pause — consistent with typed steer semantics.
- Memory journal (WI-0010) captures `ui.chunk("> {t}")` steer echoes —
  voice transcripts get journaled identically.

## What doesn't exist

- No audio capture module anywhere (grep: only the cpal dep).
- No STT path — neither local (whisper.cpp / whisper-rs / candle) nor
  provider-side (OpenAI audio, Deepgram, etc.).
- No VAD / endpointing (when does an utterance end → becomes a steer?).
- No wake/toggle chord semantics for mic on/off (bar button? chord?).
- No TTS — Skydive is voice-in/text-out; assume same (out of scope).
- No metering concept (background-listening cost — provider-dependent).

## Key design questions for brainstorm

1. **STT engine**: provider-side streaming (OpenAI realtime / Deepgram)
   vs local whisper (whisper-rs / candle) vs hybrid. Latency vs privacy
   vs no-GPU-box story. `cpal` captures; who transcribes?
2. **Endpointing**: VAD-based (silero?) vs push-to-talk vs webrtc-style.
   Push-to-talk is far simpler and matches `Esc×2` mental model.
3. **Where transcripts land**: straight to `steer_tx` (mid-run redirect)
   vs the bar's prompt field (pre-run task text). Both are the same
   `submit_prompt` path — voice is just an input method for it.
4. **Mic toggle surface**: bar button + chord? Existing chords: 0=summon,
   1=stop. A mic chord would be `Chord(2)`.
5. **Provider shape**: does the Session trait need an `audio()` path or
   is STT strictly a client-side concern (transcribe → text → steer)?
   Provider-agnostic argues client-side.
6. **Threading**: cpal runs its own callback thread; transcripts arrive
   on a channel → forward into `steer_tx` — mirrors input-events proxy.

## Constraints

- WSL/Linux dev box: ALSA/pulse present but no real mic testing —
  unit tests need a fake audio source (sample gen / prerecorded pcm).
- No new heavy deps without gate-justification — whisper-rs pulls a
  model file (download UX needed) vs provider STT pulls an API key.
- Keep provider-agnostic: `oxdive-core` trait surface should not grow
  an audio method; transcription is client-side.

## Open unknowns

- Does the bar need a mic-level indicator in BarState? (overlay has an
  actuation indicator precedent.)
- Streaming partial transcripts vs final-only (Skydive streams raw
  audio — we can't do that with text-only providers).
