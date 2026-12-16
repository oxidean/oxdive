# Option analysis — endpointing

When does an utterance end → becomes a submitted transcript?

## Option A — push-to-talk (hold-to-speak)

Chord/button held → capture; released → utterance ends → transcribe
whole clip → submit. No VAD at all.
- ✅ Dead simple, zero deps beyond cpal; deterministic; no false
  endpoints; trivially testable.
- ✅ Matches Esc×2 mental model (explicit user control).
- ❌ Not voice-first ambient (Skydive keeps listening); hold UX is
  clunkier for long dictation.

## Option B — VAD-gated always-listening (silero-vad / webrtc-vad)

Ring buffer + energy/model VAD; silence > ~700ms → end utterance.
- ✅ True barge-in ambient input (Skydive parity).
- ❌ Another dep (silero via candle/ort ≈ heavy; webrtc-vad-sys small
  C dep); false triggers on noise; needs mic permission UX story.
- ❌ Background-listening cost concern (provider STT burns $).

## Option C — push-to-talk NOW, trait leaves room for VAD later (REC)

Ship `PttGate`: `MicEvent::{Begin,End}` → `Utterance { pcm }`. The gate
is a trait — `VadGate` can land later without touching capture/STT.
- ✅ Smallest correct thing; no new deps; testable via scripted
  MicEvents.
- ❌ Ambient mode deferred.

## Recommendation

C — push-to-talk via bar mic button (press/release) + `Chord(2)` as the
hold key where the substrate reports it. VAD is a follow-up WI if users
want ambient.
