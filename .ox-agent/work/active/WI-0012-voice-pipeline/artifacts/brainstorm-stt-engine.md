# Option analysis — STT engine

Who turns PCM into text. `cpal` captures; this decides transcription.

## Option A — provider-side streaming STT (OpenAI audio / Deepgram / Groq)

WebSocket stream of PCM → partial+final transcripts. Latency ~200-400ms
to final. Needs an API key the user may already have (openai-compat
providers can offer `/audio/transcriptions` batch too — non-streaming
REST, ~1-2s per utterance).
- ✅ No model download, no GPU, small code (ws or per-utterance REST).
- ✅ Accuracy/state-of-art; Deepgram/Groq are cheap+fast.
- ❌ Privacy: mic audio leaves the box (the #1 Skydive complaint).
- ❌ Cost while listening (Skydive's metered-listening problem).
- ❌ Another env var + per-provider client code.

## Option B — local whisper (whisper-rs / candle)

GGML model on CPU/GPU, fully offline. whisper-rs wraps whisper.cpp.
- ✅ Private, free, works without any provider key.
- ❌ Model download UX (~75MB tiny, ~500MB base, ~1.5GB small); CPU
  transcription is ~1-3× realtime for tiny/base — endpoint-to-text
  lag ~1-3s on modest hardware without GPU.
- ❌ Heavy dep tree (whisper.cpp bindings, cmake-ish builds in CI).

## Option C — hybrid, pluggable `SttEngine` trait (RECOMMENDED)

```rust
trait SttEngine: Send {
    fn push(&mut self, pcm: &[f32]);          // 16kHz mono
    fn next_transcript(&mut self) -> Option<Transcript>; // partial|final
}
```
Two impls ship: `OpenAiStt` (batch REST `/audio/transcriptions` per
utterance — reuses the compat provider's existing key+base_url, zero new
env config) and `LocalWhisper` (whisper-rs, gated behind a model-path
config). VAD/endpointing lives client-side either way.
- ✅ Provider-agnostic core; privacy-choosable; tests use `FakeStt`.
- ✅ OpenAI-batch works on day one with existing `OPENAI_API_KEY`;
  whisper lands when someone wants offline.
- ❌ Trait + two impls is more surface than picking one.

## Recommendation

C — ship `OpenAiStt` first (reuses existing creds, real-time enough for
steering), `LocalWhisper` behind `voice.engine = "whisper"` +
`voice.whisper_model` extras. The trait keeps the pipeline honest.
