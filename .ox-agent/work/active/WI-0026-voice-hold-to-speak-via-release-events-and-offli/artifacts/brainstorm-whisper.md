# Brainstorm — offline STT dep shape

- **A. `whisper-rs` optional dep + `voice-local` cargo feature** —
  build weight opt-in; `OXDIVE_VOICE_ENGINE=whisper` without the
  feature errors with rebuild hint. `LocalWhisper` buffers PCM like
  OpenAiStt; `finish` runs whisper.cpp `full()` on the utterance.
  Model = `OXDIVE_VOICE_WHISPER_MODEL` ggml path.
- B. Unconditional dep — every build pays whisper.cpp compile (~min).
  Rejected.
- C. sherpa-rs/onnx — bigger binary, model zoo differences; whisper-rs
  is the ADR-pinned choice. Rejected.

Recommendation: A.
