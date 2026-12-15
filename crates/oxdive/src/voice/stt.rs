//! `SttEngine` — pluggable transcription (`voice-pipeline-shape` ADR).
//!
//! `OpenAiStt` ships first: batch `POST {base}/audio/transcriptions`
//! per utterance, reusing the compat provider's `api_key_env` +
//! `base_url` conventions (no new env config). `LocalWhisper` is a
//! recognized stub — the trait seam exists, impl lands with the dep.

use std::collections::VecDeque;

use async_trait::async_trait;
use oxdive_core::{Error, Result};

use super::Transcript;

/// PCM in → transcripts out. `push` is sync (called per frame); the
/// transcript methods are async so HTTP engines need no inner runtime.
#[async_trait]
pub trait SttEngine: Send {
    fn push(&mut self, pcm: &[f32]);
    /// `Some(Final)` once the pushed audio transcribes; engines may
    /// also yield `Partial` during capture.
    async fn next_transcript(&mut self) -> Option<Transcript>;
    /// Utterance ended — flush + produce the final transcript.
    /// Default: whatever `next_transcript` yields.
    async fn finish(&mut self) -> Option<Transcript> {
        self.next_transcript().await
    }
    /// New utterance starting — drop any stale buffered audio from an
    /// interrupted prior utterance. Default: no buffered state.
    fn reset(&mut self) {}
}

/// ~2 minutes of 16kHz mono — an accidentally-held gate can't grow
/// `buf` without bound.
const MAX_UTTERANCE_SAMPLES: usize = 16_000 * 120;
/// STT request timeout — an unparked reqwest would hang the
/// controller thread (and any Drop joining it).
const STT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// One buffered utterance → one `POST /audio/transcriptions`.
pub struct OpenAiStt {
    http: reqwest::Client,
    base_url: String,
    api_key_env: String,
    model: String,
    /// Buffered 16k mono samples for the current utterance.
    buf: Vec<f32>,
    /// Ready-made transcripts (finished utterance → Final).
    ready: VecDeque<Transcript>,
    /// Set once `buf` hits the cap — finish() warns it truncated.
    truncated: bool,
}

impl OpenAiStt {
    /// `extra`-driven config — same keys as compat (`api_key_env`,
    /// `base_url`, `voice.stt_model` for the whisper model name).
    pub fn new(
        http: reqwest::Client,
        base_url: String,
        api_key_env: String,
        model: String,
    ) -> Self {
        Self {
            http,
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key_env,
            model,
            buf: Vec::new(),
            ready: VecDeque::new(),
            truncated: false,
        }
    }

    /// Resolve the API key at call time (devin-cloud lazy-key pattern —
    /// never fail config for an unset env at construction).
    fn key(&self) -> Result<String> {
        std::env::var(&self.api_key_env)
            .map_err(|_| Error::Provider(format!("{} unset", self.api_key_env)))
    }

    /// Minimal WAV container around 16k mono f32→i16 PCM.
    fn wav_bytes(pcm: &[f32]) -> Vec<u8> {
        let n = pcm.len() * 2;
        let mut w = Vec::with_capacity(44 + n);
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36u32 + n as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
        w.extend_from_slice(&1u16.to_le_bytes()); // PCM
        w.extend_from_slice(&1u16.to_le_bytes()); // mono
        w.extend_from_slice(&16_000u32.to_le_bytes());
        w.extend_from_slice(&32_000u32.to_le_bytes()); // byte rate
        w.extend_from_slice(&2u16.to_le_bytes()); // block align
        w.extend_from_slice(&16u16.to_le_bytes()); // bits
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(n as u32).to_le_bytes());
        for &s in pcm {
            let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
            w.extend_from_slice(&v.to_le_bytes());
        }
        w
    }
}

#[async_trait]
impl SttEngine for OpenAiStt {
    fn push(&mut self, pcm: &[f32]) {
        let room = MAX_UTTERANCE_SAMPLES.saturating_sub(self.buf.len());
        if room == 0 {
            self.truncated = true;
            return;
        }
        if pcm.len() > room {
            self.buf.extend_from_slice(&pcm[..room]);
            self.truncated = true;
        } else {
            self.buf.extend_from_slice(pcm);
        }
    }

    async fn next_transcript(&mut self) -> Option<Transcript> {
        self.ready.pop_front()
    }

    async fn finish(&mut self) -> Option<Transcript> {
        if self.buf.is_empty() {
            return None;
        }
        if self.truncated {
            tracing::warn!(
                "utterance truncated at {}s cap",
                MAX_UTTERANCE_SAMPLES / 16_000
            );
            self.truncated = false;
        }
        let wav = Self::wav_bytes(&std::mem::take(&mut self.buf));
        let key = match self.key() {
            Ok(k) => k,
            Err(e) => {
                tracing::warn!("stt key: {e}");
                return None;
            }
        };
        let url = format!("{}/audio/transcriptions", self.base_url);
        let part = reqwest::multipart::Part::bytes(wav)
            .file_name("utterance.wav")
            .mime_str("audio/wav")
            .ok()?;
        let form = reqwest::multipart::Form::new()
            .text("model", self.model.clone())
            .part("file", part);
        let resp = match self
            .http
            .post(&url)
            .bearer_auth(&key)
            .multipart(form)
            .timeout(STT_TIMEOUT)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("stt request: {e}");
                return None;
            }
        };
        if !resp.status().is_success() {
            tracing::warn!("stt HTTP {}", resp.status());
            return None;
        }
        let v: serde_json::Value = match resp.json().await {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("stt json: {e}");
                return None;
            }
        };
        let text = v
            .get("text")
            .and_then(|t| t.as_str())
            .unwrap_or_default()
            .trim()
            .to_string();
        if text.is_empty() {
            tracing::warn!("stt returned empty transcript");
            None
        } else {
            Some(Transcript::Final(text))
        }
    }

    fn reset(&mut self) {
        self.buf.clear();
        self.ready.clear();
        self.truncated = false;
    }
}

/// Scripted transcripts — tests and `voice-probe` plumbing.
#[allow(dead_code)] // bin-crate pub used from tests only
pub struct FakeStt {
    pub scripted: VecDeque<Transcript>,
    pub pushed: usize,
}

#[async_trait]
impl SttEngine for FakeStt {
    fn push(&mut self, pcm: &[f32]) {
        self.pushed += pcm.len();
    }
    async fn next_transcript(&mut self) -> Option<Transcript> {
        self.scripted.pop_front()
    }
    async fn finish(&mut self) -> Option<Transcript> {
        self.scripted.pop_front()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_is_44_bytes_then_data() {
        let w = OpenAiStt::wav_bytes(&[0.0, 0.5, -0.5]);
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(&w[8..12], b"WAVE");
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()), 6);
        assert_eq!(w.len(), 44 + 6);
        // 0.5 → ~16383
        let sample = i16::from_le_bytes(w[46..48].try_into().unwrap());
        assert!((sample - 16383).abs() <= 2);
    }

    #[tokio::test]
    async fn openai_stt_posts_multipart() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/audio/transcriptions"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"text": "hello world"})),
            )
            .mount(&server)
            .await;

        let mut stt = OpenAiStt::new(
            reqwest::Client::new(),
            format!("{}/v1", server.uri()),
            "PATH".into(), // always-set env — lazy key read succeeds
            "whisper-1".into(),
        );
        stt.push(&[0.1; 800]);
        match stt.finish().await {
            Some(Transcript::Final(t)) => assert_eq!(t, "hello world"),
            other => panic!("expected Final, got {other:?}"),
        }
        let reqs = server.received_requests().await.unwrap();
        let auth = reqs[0]
            .headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        let want = format!("Bearer {}", std::env::var("PATH").unwrap());
        assert_eq!(auth, want, "missing/wrong auth header");
        let body = String::from_utf8_lossy(&reqs[0].body);
        assert!(body.contains("name=\"file\""), "missing file part: {body}");
        assert!(body.contains("name=\"model\""));
    }

    #[test]
    fn fake_stt_scripted_order() {
        let mut f = FakeStt {
            scripted: vec![Transcript::Final("a".into()), Transcript::Final("b".into())].into(),
            pushed: 0,
        };
        f.push(&[0.0; 10]);
        assert_eq!(f.pushed, 10);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            assert_eq!(f.finish().await, Some(Transcript::Final("a".into())));
            assert_eq!(f.finish().await, Some(Transcript::Final("b".into())));
            assert_eq!(f.finish().await, None);
        });
    }
}
