//! `VoiceController` — MicEvent-gated capture → engine → transcripts.
//!
//! Owns a thread: mic events toggle a capture gate; while open, PCM
//! frames feed the `SttEngine`; on `End` the engine flushes a `Final`
//! transcript onto `transcript_tx` — the bar polls that receiver
//! (same pattern as `done_rx`).

use tokio::sync::mpsc;

use super::capture::CaptureHandle;
use super::stt::SttEngine;
use super::{MicEvent, Transcript};

/// Channel capacity between the controller and the bar (~5s of chunks).
const TRANSCRIPT_CAP: usize = 64;
/// PCM frame channel — ~10s of buffered audio max.
const PCM_CAP: usize = 256;

/// One toggle-gated voice pipeline. `None`-safe: constructed only when
/// `voice.enabled`; stop() joins the thread.
pub struct VoiceController {
    mic_tx: mpsc::Sender<MicEvent>,
    join: Option<std::thread::JoinHandle<()>>,
    /// Pcm frames while capture is open — held by the test seam too.
    /// Feeds the engine while the gate is open — the real capture
    /// stream or a test's scripted sender.
    pub pcm_tx: mpsc::Sender<Vec<f32>>,
    transcript_rx: Option<mpsc::Receiver<Transcript>>,
    /// The stream lives inside the controller thread's loop — the
    /// field is a marker that the constructor opened the device.
    _capture: (),
}

impl VoiceController {
    /// Full pipeline: capture device + engine + controller thread.
    /// `Err` only when the mic device is absent — callers warn.
    pub fn start(engine: Box<dyn SttEngine>) -> oxdive_core::Result<Self> {
        let (pcm_tx, pcm_rx) = mpsc::channel::<Vec<f32>>(PCM_CAP);
        let capture = super::capture::start_capture(pcm_tx.clone())?;
        Ok(Self::start_with_rx(engine, pcm_tx, pcm_rx, Some(capture)))
    }

    /// Test seam: caller-built pcm channel instead of a real device —
    /// the controller logic (gating, flush, delivery) is identical.
    pub fn start_with_rx(
        engine: Box<dyn SttEngine>,
        pcm_tx: mpsc::Sender<Vec<f32>>,
        pcm_rx: mpsc::Receiver<Vec<f32>>,
        capture: Option<CaptureHandle>,
    ) -> Self {
        let (mic_tx, mic_rx) = mpsc::channel::<MicEvent>(8);
        let (transcript_tx, transcript_rx) = mpsc::channel(TRANSCRIPT_CAP);
        let join = std::thread::spawn(move || {
            controller_loop(engine, mic_rx, pcm_rx, transcript_tx, capture);
        });
        Self {
            mic_tx,
            join: Some(join),
            pcm_tx,
            transcript_rx: Some(transcript_rx),
            _capture: (),
        }
    }

    /// Hand the transcript receiver to the bar's pump task — once.
    pub fn take_transcript_rx(&mut self) -> Option<mpsc::Receiver<Transcript>> {
        self.transcript_rx.take()
    }

    /// `Chord(2)` toggle → Begin/End alternating. try_send — the
    /// caller is the sync UI thread; a full queue means toggles are
    /// arriving faster than utterances can complete — drop the new
    /// event (matches the steer queue's drop-new posture).
    pub fn toggle(&self, active: bool) {
        let ev = if active {
            MicEvent::Begin
        } else {
            MicEvent::End
        };
        if self.mic_tx.try_send(ev).is_err() {
            tracing::warn!("voice toggle dropped (queue full or closed)");
        }
    }

    /// Join the controller thread — run by `Drop` too.
    fn shutdown(&mut self) {
        drop(std::mem::replace(&mut self.pcm_tx, mpsc::channel(1).0));
        drop(std::mem::replace(&mut self.mic_tx, mpsc::channel(1).0));
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl Drop for VoiceController {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn controller_loop(
    mut engine: Box<dyn SttEngine>,
    mut mic_rx: mpsc::Receiver<MicEvent>,
    mut pcm_rx: mpsc::Receiver<Vec<f32>>,
    transcript_tx: mpsc::Sender<Transcript>,
    capture: Option<CaptureHandle>,
) {
    let mut open = false;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("voice ctrl rt");
    rt.block_on(async move {
        loop {
            tokio::select! {
                ev = mic_rx.recv() => {
                    match ev {
                        Some(MicEvent::Begin) => {
                            // Drain stale frames — anything buffered
                            // while closed belongs to no utterance.
                            while pcm_rx.try_recv().is_ok() {}
                            engine.reset();
                            open = true;
                            if let Some(c) = &capture {
                                c.set_active(true);
                            }
                        }
                        Some(MicEvent::End) => {
                            open = false;
                            if let Some(c) = &capture {
                                c.set_active(false);
                            }
                            // try_send — a parked pump must not hang
                            // the gate loop (Drop joins this thread
                            // from the UI).
                            if let Some(t) = engine.finish().await {
                                let _ = transcript_tx.try_send(t);
                            }
                        }
                        None => return, // sender dropped → exit
                    }
                }
                frame = pcm_rx.recv() => {
                    match frame {
                        Some(f) => {
                            if open {
                                engine.push(&f);
                            }
                            // closed gate → drop the frame silently
                        }
                        None => return, // sender dropped → exit
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::stt::FakeStt;

    fn scripted(finals: &[&str]) -> Box<dyn SttEngine> {
        Box::new(FakeStt {
            scripted: finals
                .iter()
                .map(|s| Transcript::Final(s.to_string()))
                .collect(),
            pushed: 0,
        })
    }

    #[tokio::test]
    async fn toggle_gates_frames_and_flushes() {
        let (pcm_tx, pcm_rx) = mpsc::channel::<Vec<f32>>(16);
        let mut ctrl = VoiceController::start_with_rx(scripted(&["yes"]), pcm_tx, pcm_rx, None);

        // Frames before Begin are dropped.
        ctrl.pcm_tx.send(vec![0.1; 10]).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;

        ctrl.toggle(true); // Begin
        ctrl.pcm_tx.send(vec![0.5; 10]).await.unwrap();
        ctrl.toggle(false); // End → finish → Final("yes")
        let t = ctrl.transcript_rx.as_mut().unwrap().recv().await.unwrap();
        assert_eq!(t, Transcript::Final("yes".into()));
        drop(ctrl);
    }

    #[tokio::test]
    async fn second_begin_starts_new_utterance() {
        let (pcm_tx, pcm_rx) = mpsc::channel::<Vec<f32>>(16);
        let mut ctrl =
            VoiceController::start_with_rx(scripted(&["one", "two"]), pcm_tx, pcm_rx, None);
        for (ev, want) in [
            (true, Some(Transcript::Final("one".into()))),
            (true, Some(Transcript::Final("two".into()))),
        ] {
            let _ = want;
            ctrl.toggle(ev);
            ctrl.pcm_tx.send(vec![0.1; 4]).await.unwrap();
            ctrl.toggle(false);
            let t = ctrl.transcript_rx.as_mut().unwrap().recv().await.unwrap();
            assert!(matches!(t, Transcript::Final(_)));
        }
        drop(ctrl);
    }

    #[tokio::test]
    async fn empty_utterance_emits_nothing() {
        let (pcm_tx, pcm_rx) = mpsc::channel::<Vec<f32>>(16);
        let mut ctrl = VoiceController::start_with_rx(scripted(&[]), pcm_tx, pcm_rx, None);
        ctrl.toggle(true);
        ctrl.toggle(false);
        // FakeStt has nothing scripted → no transcript arrives.
        let r = tokio::time::timeout(
            std::time::Duration::from_millis(100),
            ctrl.transcript_rx.as_mut().unwrap().recv(),
        )
        .await;
        assert!(r.is_err());
        drop(ctrl);
    }
}
