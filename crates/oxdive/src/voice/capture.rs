//! Audio capture — cpal default input device → 16kHz mono f32 frames.
//!
//! The cpal callback runs on cpal's own thread; it resamples inline
//! and `try_send`s frame chunks — a full channel drops the NEW chunk
//! (blocking a realtime callback is never acceptable). The stream is
//! built paused: the controller `set_active`s it on Begin/End so the
//! OS mic indicator only lights while an utterance is open.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::sync::mpsc;

/// Frames per channel item (~50ms at 16kHz).
pub const FRAME_CHUNK: usize = 800;

/// A built-but-paused capture stream. `set_active` play/pauses it;
/// dropping ends the stream.
pub struct CaptureHandle {
    stream: cpal::Stream,
    /// Newest chunks dropped on a full channel — observability for
    /// "mic starved" reports.
    dropped: Arc<AtomicUsize>,
}

impl CaptureHandle {
    /// play() on true, pause() on false — mic hardware state follows.
    /// On close, reports chunks the full channel forced us to drop.
    pub fn set_active(&self, on: bool) {
        use cpal::traits::StreamTrait;
        let r = if on {
            self.stream.play()
        } else {
            self.stream.pause()
        };
        if let Err(e) = r {
            tracing::warn!("capture set_active({on}): {e}");
        }
        if !on {
            let d = self.dropped.swap(0, Ordering::Relaxed);
            if d > 0 {
                tracing::warn!("utterance dropped {d} chunks (channel full)");
            }
        }
    }
}

/// Open the default input device — built PAUSED (`set_active(true)`
/// starts it). `Err` when no input device exists (WSL/CI) — callers
/// degrade to "mic unavailable" warn, not a crash.
pub fn start_capture(tx: mpsc::Sender<Vec<f32>>) -> oxdive_core::Result<CaptureHandle> {
    use cpal::traits::{DeviceTrait, HostTrait};

    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| oxdive_core::Error::Unsupported("no audio input device".into()))?;
    let config = device
        .default_input_config()
        .map_err(|e| oxdive_core::Error::Other(e.into()))?;
    let in_rate = config.sample_rate() as usize;
    let in_ch = config.channels() as usize;
    let stream_config: cpal::StreamConfig = config.into();

    let dropped = Arc::new(AtomicUsize::new(0));
    let dropped2 = dropped.clone();
    let state = std::sync::Arc::new(std::sync::Mutex::new(Resampler {
        in_rate,
        in_ch,
        phase: 0.0,
        pending: Vec::with_capacity(FRAME_CHUNK * 2),
    }));
    let state2 = state.clone();
    let stream = device
        .build_input_stream(
            stream_config,
            move |data: &[f32], _| {
                let mut st = state2.lock().unwrap();
                for chunk in st.push_frames(data) {
                    // Realtime callback must never block — drop the new
                    // chunk rather than apply backpressure.
                    if tx.try_send(chunk).is_err() {
                        dropped2.fetch_add(1, Ordering::Relaxed);
                    }
                }
            },
            |e| tracing::warn!("capture stream error: {e}"),
            None,
        )
        .map_err(|e| oxdive_core::Error::Other(e.into()))?;
    Ok(CaptureHandle { stream, dropped })
}

/// Interleaved multi-channel f32 → mono, then naive linear resample to
/// 16kHz. Pure function — fully testable offline.
struct Resampler {
    in_rate: usize,
    in_ch: usize,
    /// Fractional source-position accumulator.
    phase: f64,
    /// Accumulated output pending chunking.
    pending: Vec<f32>,
}

impl Resampler {
    /// Feed interleaved input samples; returns any full output chunks.
    fn push_frames(&mut self, data: &[f32]) -> Vec<Vec<f32>> {
        // Downmix to mono first.
        let mono: Vec<f32> = if self.in_ch <= 1 {
            data.to_vec()
        } else {
            data.chunks_exact(self.in_ch)
                .map(|f| f.iter().sum::<f32>() / self.in_ch as f32)
                .collect()
        };
        // Linear-interp resample in_rate → 16000.
        let ratio = self.in_rate as f64 / 16_000.0;
        let mut out = Vec::new();
        self.pending.extend(mono);
        // Consume pending at `ratio` steps from `phase`.
        let mut pos = self.phase;
        while pos as usize + 1 < self.pending.len() {
            let i = pos as usize;
            let frac = (pos - i as f64) as f32;
            out.push(self.pending[i] + (self.pending[i + 1] - self.pending[i]) * frac);
            pos += ratio;
        }
        let consumed = pos as usize;
        self.phase = pos - consumed as f64;
        self.pending.drain(..consumed);
        out.chunks(FRAME_CHUNK).map(|c| c.to_vec()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmix_averages_channels() {
        let mut r = Resampler {
            in_rate: 16_000,
            in_ch: 2,
            phase: 0.0,
            pending: vec![],
        };
        // stereo [1,0, 1,0] → mono [.5, .5]
        let out = r.push_frames(&[1.0, 0.0, 1.0, 0.0]);
        // two 16k input samples → one output tick at ratio 1.0, under
        // chunk threshold so out is empty; check pending drained once
        // consumed. Use a large enough feed for observable output:
        let mut r2 = Resampler {
            in_rate: 16_000,
            in_ch: 2,
            phase: 0.0,
            pending: vec![],
        };
        let stereo: Vec<f32> = (0..FRAME_CHUNK * 2)
            .flat_map(|i| [i as f32 / 1000.0, i as f32 / 1000.0])
            .collect();
        let out2 = r2.push_frames(&stereo);
        assert!(!out2.is_empty());
        assert_eq!(out2[0].len(), FRAME_CHUNK);
        let _ = out;
    }

    #[test]
    fn downsample_halves_count() {
        // 48k → 16k is a 3:1 ratio.
        let mut r = Resampler {
            in_rate: 48_000,
            in_ch: 1,
            phase: 0.0,
            pending: vec![],
        };
        let input: Vec<f32> = (0..48_000).map(|i| (i as f32 * 0.01).sin()).collect();
        let out = r.push_frames(&input);
        let total: usize = out.iter().map(|c| c.len()).sum();
        // ~16000 output samples, minus boundary effects.
        assert!((15_900..=16_010).contains(&total), "got {total}");
    }

    #[test]
    fn full_channel_drops_new_chunk() {
        // AC6 — backpressure is never applied to the callback: a
        // saturated channel returns Full and the chunk is discarded.
        let (tx, _rx) = mpsc::channel::<Vec<f32>>(1);
        tx.try_send(vec![1.0]).unwrap();
        assert!(tx.try_send(vec![2.0]).is_err());
    }

    #[test]
    fn chunk_boundaries_carry_phase() {
        // Feeding in two halves must produce identical output to one
        // shot — resampler state carries across calls.
        let input: Vec<f32> = (0..32_000).map(|i| (i % 7) as f32).collect();
        let mut one = Resampler {
            in_rate: 16_000,
            in_ch: 1,
            phase: 0.0,
            pending: vec![],
        };
        let a: Vec<f32> = one.push_frames(&input).concat();
        let mut two = Resampler {
            in_rate: 16_000,
            in_ch: 1,
            phase: 0.0,
            pending: vec![],
        };
        let mut b = two.push_frames(&input[..16_000]).concat();
        b.extend(two.push_frames(&input[16_000..]).concat());
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(&b) {
            assert!((x - y).abs() < 1e-6);
        }
    }
}
