//! Voice input — WI-0012, `voice-pipeline-shape` +
//! `voice-transcript-delivery` ADRs.
//!
//! Push-to-talk-toggle capture (cpal) → `SttEngine` transcription →
//! `Transcript::Final` text fed to the bar's `submit_prompt` — the
//! same steer path typed text takes (a second producer; zero
//! `Session`/`SessionLoop` changes).

pub mod capture;
pub mod ctrl;
pub mod stt;

/// Toggle event — `Chord(2)` produces `Begin`/`End` pairs (the chord
/// tracker is press-only; hold-to-speak needs `InputEvent` release
/// semantics, deferred).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MicEvent {
    Begin,
    End,
}

/// Engine output. `Partial` exists for future streaming engines —
/// v1 (batch REST) emits `Final` only.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)] // Partial lands with a streaming engine
pub enum Transcript {
    Partial(String),
    Final(String),
}
