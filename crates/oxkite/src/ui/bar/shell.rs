//! Shell topology (bar-shell-topology ADR): one persistent `App` hosts
//! the bar; the shell owns the `input_events` leg for process life and
//! feeds each session a proxy `mpsc` receiver. `Chord(0)` summons
//! (hide/show), `Chord(1)` + the stop button share the halt path.

use std::time::Duration;

use gpui::{App, AppContext, Bounds, Context, Entity, Task, WindowBounds, WindowOptions, px, size};
use tokio::sync::mpsc;

use oxkite_core::Result;
use oxkite_core::computer::DisplayInfo;
use oxkite_core::provider::SessionCfg;

use crate::computer::InputEvent;
use crate::ui::overlay::GpuiOverlay;
use crate::ui::overlay::window::OverlayBackend;
use crate::ui::overlay::window::open_overlay;

use super::input::PromptInput;
use super::sink::BarUiSink;
use super::state::BarState;
use super::view::BarView;

/// A live session's handles.
pub struct SessionHandle {
    /// Feeds `Activity`/`Chord(1)` into the session loop.
    pub proxy_tx: mpsc::Sender<InputEvent>,
    /// Feeds steer text into the session loop (mid-run-steering ADR).
    pub steer_tx: mpsc::Sender<String>,
    /// Owns the overlay surface + the done-watcher task.
    _watcher: Task<()>,
}

/// The shell's entity — owns bar state + the live session.
pub struct Shell {
    /// Shared bar model — survives bar-window close/reopen.
    pub bar: Entity<BarState>,
    /// Live bar window (None while hidden).
    pub window: Option<gpui::AnyWindowHandle>,
    /// Live session handle.
    pub session: Option<SessionHandle>,
    sink: BarUiSink,
    displays: Vec<DisplayInfo>,
    backend: OverlayBackend,
    /// WI-0012 voice pipeline — Some only when `OXKITE_VOICE` enables
    /// it AND a mic device exists (else a one-time warn already fired).
    voice: Option<crate::voice::ctrl::VoiceController>,
    /// Mic toggle state — mirrored into BarState.mic_active for the
    /// view chip.
    mic_active: bool,
}

/// Returned by `open_shell` — the entity + the long-lived tasks that
/// must outlive the App::run callback (gpui `Task` cancels on drop).
pub struct ShellApp {
    pub shell: Entity<Shell>,
    _ui_drainer: Task<()>,
    _events_reader: Option<Task<()>>,
    _voice_pump: Option<Task<()>>,
}

/// Wire the shell inside `App::run`: bar-state entity, `BarUiSink`
/// drainer, input-events reader, `Shell` entity.
pub fn open_shell(
    cx: &mut App,
    displays: Vec<DisplayInfo>,
    backend: OverlayBackend,
    events: Option<mpsc::Receiver<InputEvent>>,
) -> Result<ShellApp> {
    let bar = cx.new(|_| BarState::default());
    // WI-0015: macOS grant hint — one warn line when critical TCC grants
    // are missing at bar open (contract 6; not the deferred walkthrough).
    #[cfg(target_os = "macos")]
    {
        if let Some(hint) =
            crate::doctor::grants_missing_hint(&crate::computer::macos::probe_grants())
        {
            bar.update(cx, |s, _| s.warn_line(&hint));
        }
    }
    let (sink, sink_rx) = BarUiSink::channel();

    // UiOp drainer: channel → bar state (lives for app life).
    let ui_drainer = {
        let bar = bar.clone();
        cx.spawn(async move |cx| {
            while let Ok(op) = sink_rx.recv().await {
                bar.update(cx, |s, _| s.apply(op));
            }
        })
    };

    // WI-0012: voice pipeline — env-gated, mic-device-fallible.
    let (voice, transcript_rx) = match build_voice() {
        Ok(mut v) => {
            let rx = v.take_transcript_rx();
            (Some(v), rx)
        }
        Err(e) => {
            tracing::warn!("voice unavailable: {e}");
            (None, None)
        }
    };

    let shell = cx.new(|_| Shell {
        bar,
        window: None,
        session: None,
        sink,
        displays,
        backend,
        voice,
        mic_active: false,
    });

    // Voice transcript pump — Final transcripts route through the
    // same submit path as typed text (voice-transcript-delivery ADR).
    // The Task MUST live in ShellApp — gpui cancels on drop.
    let voice_pump = transcript_rx.map(|mut rx| {
        let shell = shell.clone();
        cx.spawn(async move |cx| {
            while let Some(t) = rx.recv().await {
                if let crate::voice::Transcript::Final(text) = t {
                    // shell.update returns () in this gpui version —
                    // a dead entity just no-ops the update.
                    shell.update(cx, |s, cx| s.submit_voice(text, cx));
                }
            }
        })
    });

    // Launch opens the bar (QuitMode::Explicit keeps the app alive
    // across hide/summon cycles).

    // Input-events reader: Chord(0) toggles the bar; everything else
    // forwards into the live session's proxy channel.
    let events_reader = events.map(|mut rx| {
        let shell = shell.clone();
        cx.spawn(async move |cx| {
            while let Some(ev) = rx.recv().await {
                match ev {
                    InputEvent::Chord(0) => {
                        shell.update(cx, |s, cx| s.summon(cx));
                    }
                    // Mic toggle is bar-owned — consume before the
                    // session-forward arm (voice-transcript-delivery).
                    InputEvent::Chord(2) => {
                        shell.update(cx, |s, cx| s.toggle_mic(cx));
                    }
                    // Hold-to-speak end (hold-to-speak-release ADR) —
                    // explicit End, not a toggle: a release while the
                    // mic is already off must be a no-op.
                    InputEvent::ChordRelease(2) => {
                        shell.update(cx, |s, cx| s.release_mic(cx));
                    }
                    other => {
                        let tx =
                            shell.update(cx, |s, _| s.session.as_ref().map(|h| h.proxy_tx.clone()));
                        // Await the send outside the entity lock — a
                        // full channel applies backpressure instead of
                        // dropping a stop chord.
                        if let Some(tx) = tx {
                            let _ = tx.send(other).await;
                        }
                    }
                }
            }
        })
    });

    shell.update(cx, |s, cx| s.summon(cx));

    Ok(ShellApp {
        shell,
        _ui_drainer: ui_drainer,
        _events_reader: events_reader,
        _voice_pump: voice_pump,
    })
}

impl Shell {
    /// A cloneable handle onto the session loop's UI channel — probes
    /// and future surfaces feed ops through it.
    pub fn ui_sink(&self) -> BarUiSink {
        self.sink.clone()
    }

    /// `Chord(0)` — hidden → open + focus; visible+focused → hide;
    /// visible+unfocused → activate.
    fn summon(&mut self, cx: &mut Context<Self>) {
        if let Some(h) = self.window {
            if h.update(cx, |_, w, _| w.is_window_active())
                .unwrap_or(false)
            {
                let _ = h.update(cx, |_, w, _| w.remove_window());
                self.window = None;
                return;
            }
            if h.update(cx, |_, w, _| w.activate_window()).is_ok() {
                return;
            }
            self.window = None; // dead handle — reopen below
        }
        self.open_bar(cx);
    }

    /// Hide the bar (Esc / its close path).
    pub fn hide_bar(&mut self, cx: &mut Context<Self>) {
        if let Some(h) = self.window.take() {
            let _ = h.update(cx, |_, w, _| w.remove_window());
        }
    }

    /// Open (or reopen) the bar window over the shared `BarState`.
    fn open_bar(&mut self, cx: &mut Context<Self>) {
        let bounds = Bounds::centered(None, size(px(680.0), px(420.0)), cx);
        let bar = self.bar.clone();
        let shell = cx.entity();
        let task = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                focus: true,
                is_movable: true,
                is_resizable: false,
                app_id: Some("oxidean.oxkite.bar".into()),
                ..Default::default()
            },
            move |window, cx| {
                let prompt = cx.new(PromptInput::new);
                let focus = prompt.read(cx).focus.clone();
                window.focus(&focus, cx);
                cx.new(|cx| BarView::new(bar.clone(), prompt, shell.clone(), cx))
            },
        );
        cx.spawn(async move |weak, cx| match task.await {
            Ok(h) => {
                let _ = weak.update(cx, |s, _| s.window = Some(h.into()));
            }
            Err(e) => {
                // stderr too — a resident app with no window and no
                // message is a silent black hole (e.g. a Windows build
                // missing compiled D3D11 shaders).
                eprintln!("oxkite: bar window failed to open: {e:?}");
                tracing::warn!("bar window open failed: {e:?}");
            }
        })
        .detach();
    }

    /// `Chord(2)` — toggle mic capture (voice enabled + device only;
    /// otherwise a one-line warn, never a panic).
    pub fn toggle_mic(&mut self, cx: &mut Context<Self>) {
        match &self.voice {
            Some(v) => {
                self.mic_active = !self.mic_active;
                v.toggle(self.mic_active);
                let on = self.mic_active;
                self.bar.update(cx, |b, _| b.mic_active = on);
            }
            None => self.bar.update(cx, |b, _| {
                b.warn_line("voice disabled — set OXKITE_VOICE=1")
            }),
        }
    }

    /// `ChordRelease(2)` — hold-to-speak released. Explicit End only:
    /// releasing while already off is a no-op (a press-only/toggle
    /// user never sees releases affect state they didn't open).
    pub fn release_mic(&mut self, cx: &mut Context<Self>) {
        if self.mic_active
            && let Some(v) = &self.voice
        {
            self.mic_active = false;
            v.toggle(false);
            self.bar.update(cx, |b, _| b.mic_active = false);
        }
    }

    /// A finalized voice transcript — identical routing to a typed
    /// prompt. The 🎙 marker rides IN the steered/task text so the
    /// journal's `> {t}` echo keeps the voice distinction
    /// (voice-transcript-delivery ADR).
    pub fn submit_voice(&mut self, text: String, cx: &mut Context<Self>) {
        let marked = format!("🎙 {text}");
        if let Some(h) = &self.session {
            match h.steer_tx.try_send(marked.clone()) {
                Ok(()) => self.bar.update(cx, |b, _| b.voice_submit(&marked)),
                Err(mpsc::error::TrySendError::Full(_)) => self
                    .bar
                    .update(cx, |b, _| b.warn_line("steer queue full — try again")),
                Err(mpsc::error::TrySendError::Closed(_)) => self.bar.update(cx, |b, _| {
                    b.warn_line("session ended — resubmit to start a new one")
                }),
            }
        } else {
            self.start_session_voice(marked, cx);
        }
    }

    /// Prompt submitted with a live session running — steers the
    /// session (mid-run-steering ADR); the prompt row doubles as the
    /// `ask` input (Ask cards resolved by the view).
    pub fn submit_prompt(&mut self, text: &str, cx: &mut Context<Self>) {
        if let Some(h) = &self.session {
            match h.steer_tx.try_send(text.to_string()) {
                Ok(()) => self.bar.update(cx, |b, _| b.user_submit(text)),
                Err(mpsc::error::TrySendError::Full(_)) => self
                    .bar
                    .update(cx, |b, _| b.warn_line("steer queue full — try again")),
                // Session thread exited but the done-watcher hasn't
                // cleared the handle yet — don't silently drop the
                // text or leak the surface by clearing early.
                Err(mpsc::error::TrySendError::Closed(_)) => self.bar.update(cx, |b, _| {
                    b.warn_line("session ended — resubmit to start a new one")
                }),
            }
        } else {
            self.start_session(text.to_string(), cx);
        }
    }

    /// Stop button → synthetic `Chord(1)` into the session proxy — the
    /// same halt path as the real hotkey (bar-shell-topology ADR).
    /// Send on a task so a full channel applies backpressure instead
    /// of dropping the stop.
    pub fn stop_session(&mut self, cx: &mut Context<Self>) {
        if let Some(h) = &self.session {
            let tx = h.proxy_tx.clone();
            cx.spawn(async move |_, _| {
                let _ = tx.send(InputEvent::Chord(1)).await;
            })
            .detach();
        }
    }

    /// Spawn the session thread + overlay surface + done-watcher.
    fn start_session(&mut self, text: String, cx: &mut Context<Self>) {
        self.start_session_inner(text, cx, false);
    }

    /// Voice-transcript task text — 🎙 echo instead of ›.
    fn start_session_voice(&mut self, text: String, cx: &mut Context<Self>) {
        self.start_session_inner(text, cx, true);
    }

    fn start_session_inner(&mut self, text: String, cx: &mut Context<Self>, voice: bool) {
        let cfg = shell_cfg();
        let (proxy_tx, proxy_rx) = mpsc::channel(64);
        let (steer_tx, steer_rx) = mpsc::channel::<String>(64);
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let (overlay, overlay_rx) = GpuiOverlay::channel();
        let surface = open_overlay(cx, self.displays.clone(), self.backend, overlay_rx)
            .map_err(|e| tracing::warn!("overlay unavailable: {e}"))
            .ok();
        let sink = self.sink.clone();
        let task = text.clone();
        std::thread::spawn(move || {
            let r = crate::run_session_with_sink(
                cfg,
                task,
                overlay,
                sink,
                crate::session::SessionInput {
                    events: Some(proxy_rx),
                    texts: Some(steer_rx),
                },
            );
            let _ = done_tx.send(r);
        });
        self.bar.update(cx, |b, _| {
            if voice {
                b.voice_submit(&text);
            } else {
                b.user_submit(&text);
            }
        });

        // Done-watcher owns the surface — on session end it closes the
        // overlay windows, then dropping it cancels drainer/ticker.
        let watcher = cx.spawn(async move |weak, cx| {
            let mut surface = surface;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(300))
                    .await;
                let done = match done_rx.try_recv() {
                    Ok(r) => {
                        if let Err(e) = &r {
                            tracing::warn!("session ended: {e}");
                        }
                        Some(Ok(r))
                    }
                    // Session thread died without reporting (panic or
                    // send failure) — same teardown path.
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        Some(Err("session thread ended without a status".to_string()))
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => None,
                };
                let Some(done) = done else { continue };
                if let Some(surface) = surface.take() {
                    cx.update(|cx| surface.close_windows(cx));
                }
                weak.update(cx, |s, cx| {
                    s.session = None;
                    s.bar.update(cx, |b, _| {
                        b.session_ended();
                        match &done {
                            Ok(Err(e)) => b.warn_line(&format!("session error: {e}")),
                            Err(msg) => b.warn_line(msg),
                            Ok(Ok(())) => {}
                        }
                    });
                })
                .ok();
                break;
            }
        });
        self.session = Some(SessionHandle {
            proxy_tx,
            steer_tx,
            _watcher: watcher,
        });
    }
}

/// Voice pipeline construction — `OXKITE_VOICE=1` opts in;
/// `OXKITE_VOICE_ENGINE` (openai|whisper — whisper needs the
/// `voice-local` feature + `OXKITE_VOICE_WHISPER_MODEL`), `OXKITE_VOICE_STT_MODEL`,
/// `OXKITE_VOICE_API_KEY_ENV`, `OXKITE_BASE_URL` configure the engine.
/// `Err(Unsupported)` when disabled — callers warn + carry on.
fn build_voice() -> oxkite_core::Result<crate::voice::ctrl::VoiceController> {
    if !std::env::var("OXKITE_VOICE").is_ok_and(|v| v == "1" || v == "true") {
        return Err(oxkite_core::Error::Unsupported("voice disabled".into()));
    }
    if std::env::var("OXKITE_VOICE_ENGINE").as_deref() == Ok("whisper") {
        #[cfg(feature = "voice-local")]
        {
            let model = std::env::var("OXKITE_VOICE_WHISPER_MODEL").map_err(|_| {
                oxkite_core::Error::Unsupported(
                    "OXKITE_VOICE_WHISPER_MODEL unset — ggml model path".into(),
                )
            })?;
            let engine = crate::voice::stt::LocalWhisper::new(std::path::Path::new(&model))?;
            return crate::voice::ctrl::VoiceController::start(Box::new(engine));
        }
        #[cfg(not(feature = "voice-local"))]
        return Err(oxkite_core::Error::Unsupported(
            "whisper engine needs the voice-local feature — rebuild with --features voice-local"
                .into(),
        ));
    }
    let engine: Box<dyn crate::voice::stt::SttEngine> =
        Box::new(crate::voice::stt::OpenAiStt::new(
            reqwest::Client::new(),
            std::env::var("OXKITE_BASE_URL").unwrap_or_else(|_| "http://localhost:11434/v1".into()),
            std::env::var("OXKITE_VOICE_API_KEY_ENV").unwrap_or_else(|_| "OPENAI_API_KEY".into()),
            std::env::var("OXKITE_VOICE_STT_MODEL").unwrap_or_else(|_| "whisper-1".into()),
        ));
    crate::voice::ctrl::VoiceController::start(engine)
}

/// Session config for shell sessions — env-driven (OXKITE_*).
fn shell_cfg() -> SessionCfg {
    let mut cfg = SessionCfg {
        provider_id: std::env::var("OXKITE_PROVIDER").unwrap_or_else(|_| "openai-compat".into()),
        model: std::env::var("OXKITE_MODEL").ok(),
        base_url: std::env::var("OXKITE_BASE_URL").ok(),
        extra: serde_json::Map::new(),
    };
    if std::env::var("OXKITE_VISION").is_ok_and(|v| v == "1" || v == "true") {
        cfg.extra.insert("vision".into(), true.into());
    }
    cfg
}

#[cfg(test)]
mod tests {
    //! Display-requiring bar test — same subprocess pattern as
    //! `overlay_probe_subprocess` (GPUI needs the real main thread).

    #[test]
    #[ignore = "needs a real display — OXKITE_TEST_DISPLAY=1"]
    fn bar_probe_subprocess() {
        if std::env::var_os("OXKITE_TEST_DISPLAY").is_none() {
            return;
        }
        let exe = std::env::current_exe().unwrap();
        let bin = exe
            .parent()
            .and_then(|p| p.parent())
            .map(|p| p.join("oxkite"))
            .filter(|p| p.exists())
            .unwrap_or(exe);
        let out = std::process::Command::new(bin)
            .arg("bar-probe")
            .env("OXKITE_TEST_DISPLAY", "1")
            .output()
            .expect("spawn bar-probe");
        assert!(
            out.status.success(),
            "bar-probe failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
