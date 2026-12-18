// oxkite — cross-platform desktop agent (provider-agnostic SkyDive).
// Wiring only: module map per `context/decisions/crate-topology.md`.

// Windows GUI subsystem: launching oxkite.exe must not allocate a console
// window alongside the GPUI bar/overlay. CLI invocations still inherit the
// parent console's stdio handles, so `oxkite run|doctor|…` from a terminal
// keeps printing. `not(test)` keeps `cargo test` binaries console-attached.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod computer;

/// Host substrate type — `detect()` + `input_events()`/`pointer_pos()`
/// exist on both platform impls.
#[cfg(target_os = "linux")]
pub(crate) type HostComputer = computer::LinuxComputer;
#[cfg(windows)]
pub(crate) type HostComputer = computer::WindowsComputer;
#[cfg(target_os = "macos")]
pub(crate) type HostComputer = computer::MacComputer;
mod doctor;
#[cfg(all(
    test,
    any(target_os = "linux", target_os = "windows", target_os = "macos")
))]
mod e2e;
mod instructions;
mod mcp;
mod memory;
mod provider;
mod session;
#[cfg(test)]
mod testkit;
mod ui;
mod voice;

use oxkite_core::overlay::Overlay;
use oxkite_core::provider::{Provider, SessionCfg};

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("run") => {
            if let Err(e) = cmd_run(&args[1..]) {
                eprintln!("run failed: {e}");
                std::process::exit(1);
            }
        }
        Some("mcp-serve") => {
            if let Err(e) = mcp::cmd_serve(&args[1..]) {
                eprintln!("mcp-serve failed: {e}");
                std::process::exit(1);
            }
        }
        Some("bar-probe") => {
            // Debug/test aid: open the real bar shell on the main
            // thread, feed UiOps through BarUiSink, resolve a parked
            // review, assert BarState. The display-gated test drives
            // this (overlay-probe precedent: GPUI needs thread 0).
            if let Err(e) = bar_probe() {
                eprintln!("bar-probe failed: {e}");
                std::process::exit(1);
            }
        }
        Some("overlay-probe") => {
            // Debug/test aid: open the overlay on the REAL main thread,
            // feed it ops, then quit. The display-gated test drives this
            // (GPUI's Linux app must run on thread 0 — inside `cargo
            // test` window creation on a test thread crashes natively).
            if let Err(e) = overlay_probe() {
                eprintln!("overlay-probe failed: {e}");
                std::process::exit(1);
            }
        }
        Some("sessions") => {
            cmd_sessions(&args[1..]);
        }
        Some("doctor") => {
            std::process::exit(doctor::cmd(&args[1..]));
        }
        Some("help") | Some("-h") | Some("--help") => {
            print_help();
        }
        _ => {
            // OXKITE_PROBE=1 — print the detected substrate capabilities and
            // exit. Manual debugging aid.
            if std::env::var_os("OXKITE_PROBE").is_some() {
                use oxkite_core::computer::Computer;
                let c = HostComputer::detect();
                let caps = c.capabilities();
                eprintln!("caps: {caps:?}");
                #[cfg(target_os = "macos")]
                eprintln!("grants: {:?}", c.probe());
                eprintln!("pointer: {:?}", c.pointer_pos());
                // capabilities() reports leg presence without starting
                // the listener — input_events() would spawn the portal
                // session (and its consent dialog) as a side effect.
                eprintln!("input-events leg: {}", caps.global_hotkey);
                return;
            }
            // Bare launch = the floating bar shell (WI-0004).
            if let Err(e) = cmd_bar() {
                eprintln!("bar failed: {e}");
                std::process::exit(1);
            }
        }
    }
}

/// `oxkite help` / `-h` / `--help` — the whole CLI surface in one
/// place. Test-gated env vars live in `docs/test-plan.md` §4.
fn print_help() {
    println!(
        "oxkite — cross-platform desktop agent (provider-agnostic SkyDive)\n\
         \n\
         usage: oxkite [command] [args]\n\
         \n\
         commands:\n\
         \x20 (no args)          launch the floating bar (stays resident)\n\
         \x20 run [flags] <task> run a session — `oxkite run --help`\n\
         \x20 sessions list      list recent session journals\n\
         \x20 sessions show <id> replay a session journal\n\
         \x20 mcp-serve          MCP computer-tools server over stdio\n\
         \x20                     [--review deny|elicit]\n\
         \x20 doctor [--open]    capability/permission checklist;\n\
         \x20                     --open follows remediation deep-links\n\
         \x20 bar-probe          debug: bar shell ops on a real display\n\
         \x20 overlay-probe      debug: overlay windows on a real display\n\
         \x20 help               this text\n\
         \n\
         env:\n\
         \x20 OXKITE_PROBE=1     print detected substrate caps, exit\n\
         \x20 OXKITE_VOICE=1     enable voice in the bar\n\
         \x20 OXKITE_PROVIDER / OXKITE_MODEL / OXKITE_BASE_URL / OXKITE_VISION\n\
         \x20                   session defaults for bar-launched runs\n\
         \x20 OXKITE_VOICE_ENGINE=whisper + OXKITE_VOICE_WHISPER_MODEL\n\
         \x20                   local STT (needs a voice-local build)\n\
         \x20 OXKITE_VOICE_API_KEY_ENV / OXKITE_VOICE_STT_MODEL\n\
         \x20                   remote-STT credential/model overrides\n\
         \x20 DEVIN_API_KEY / DEVIN_ORG_ID\n\
         \x20                   devin-cloud provider credentials\n\
         \x20 OXKITE_ACP_AGENT / OXKITE_ACP_AGENT_ARGS\n\
         \x20                   override the acp:<name> agent binary\n\
         \x20 testing env (OXKITE_TEST_DISPLAY, OXKITE_LIVE_*, …)\n\
         \x20                   see docs/test-plan.md §4"
    );
}

/// Pick the overlay backend for this host — X11 vs Wayland on Linux,
/// always WinPopup on Windows. `None` → degrade to NullOverlay.
#[cfg(target_os = "linux")]
fn session_overlay_backend() -> Option<ui::overlay::window::OverlayBackend> {
    ui::overlay::window::backend_for(&computer::linux::detect::probe().kind)
}

#[cfg(windows)]
fn session_overlay_backend() -> Option<ui::overlay::window::OverlayBackend> {
    Some(ui::overlay::window::OverlayBackend::WinPopup)
}

#[cfg(target_os = "macos")]
fn session_overlay_backend() -> Option<ui::overlay::window::OverlayBackend> {
    Some(ui::overlay::window::OverlayBackend::MacPopup)
}

/// `oxkite` (no args) — the floating bar shell. One GPUI `App` owns the
/// bar window and each session's overlay; `QuitMode::Explicit` keeps
/// the shell alive across hide/summon cycles. Headless → `bar:false`,
/// non-zero exit (plan S5).
fn cmd_bar() -> oxkite_core::Result<()> {
    let displays = computer::displays().unwrap_or_default();
    let Some(backend) = session_overlay_backend() else {
        eprintln!("bar:false — no usable display");
        std::process::exit(1);
    };
    if displays.is_empty() {
        eprintln!("bar:false — no usable display");
        return Err(oxkite_core::Error::Unsupported(
            "no usable display for the bar".into(),
        ));
    }
    let computer = HostComputer::detect();
    // A broken input leg degrades to launch/click-only summon — the
    // bar itself still works (overlay-availability degrade spirit).
    let events = computer.input_events().and_then(|r| {
        r.map_err(|e| {
            tracing::warn!("input-events leg unavailable, summon hotkey off: {e}");
        })
        .ok()
    });
    let open_err = std::sync::Arc::new(std::sync::Mutex::new(None));
    let open_err2 = open_err.clone();
    gpui_platform::application()
        .with_quit_mode(gpui::QuitMode::Explicit)
        .run(move |cx: &mut gpui::App| {
            ui::bar::view::bind_keys(cx);
            match ui::bar::shell::open_shell(cx, displays, backend, events) {
                // Tasks cancel on drop — ShellApp holds the drainer +
                // events reader + window collector; forget for app life.
                Ok(app) => std::mem::forget(app),
                Err(e) => {
                    *open_err2.lock().unwrap() = Some(e);
                    cx.quit();
                }
            }
        });
    match open_err.lock().unwrap().take() {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// `oxkite bar-probe` — opens the shell on the main thread, feeds
/// chunk/status/warn + a parked review through `BarUiSink`, resolves
/// it on the bar entity, asserts the state landed, quits. Exit 0 =
/// the bar stack works on this display.
fn bar_probe() -> oxkite_core::Result<()> {
    use std::sync::{Arc, Mutex};
    let displays = computer::displays().unwrap_or_default();
    if displays.is_empty() {
        return Err(oxkite_core::Error::Unsupported("no displays".into()));
    }
    let Some(backend) = session_overlay_backend() else {
        return Err(oxkite_core::Error::Unsupported("no overlay backend".into()));
    };
    let proof = Arc::new(Mutex::new((0usize, false, false)));
    let proof2 = proof.clone();
    gpui_platform::application()
        .with_quit_mode(gpui::QuitMode::Explicit)
        .run(move |cx: &mut gpui::App| {
            ui::bar::view::bind_keys(cx);
            let app = match ui::bar::shell::open_shell(cx, displays, backend, None) {
                Ok(a) => a,
                Err(e) => {
                    tracing::warn!("open_shell: {e}");
                    cx.quit();
                    return;
                }
            };
            let shell = app.shell.clone();
            std::mem::forget(app); // drainer + reader live for app life
            cx.spawn(async move |cx| {
                use crate::session::UiSink;
                let (mut sink, bar) = cx.update(|cx| {
                    let s = shell.read(cx);
                    (s.ui_sink(), s.bar.clone())
                });
                sink.chunk("probe-line");
                sink.status(oxkite_core::provider::SessionStatus::Thinking);
                sink.warn("probe-warn");
                let req = oxkite_core::safety::ReviewRequest {
                    index: 7,
                    action: oxkite_core::action::Action::Wait { ms: 1 },
                };
                let review = cx.spawn(async move |_| sink.review(&req).await);
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(400))
                    .await;
                let (lines, pending_review) = cx.update(|cx| {
                    let b = bar.read(cx);
                    (
                        b.transcript.len(),
                        matches!(
                            &b.pending,
                            Some(ui::bar::state::Pending::Review { index: 7, .. })
                        ),
                    )
                });
                bar.update(cx, |b, _| b.resolve_review(true));
                let approved = review.await;
                *proof2.lock().unwrap() = (lines, pending_review, approved);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    let (n, pending_review, approved) = *proof.lock().unwrap();
    eprintln!("bar-probe: lines={n} review_pending={pending_review} approved={approved}");
    if n >= 3 && pending_review && approved {
        Ok(())
    } else {
        Err(oxkite_core::Error::Other(anyhow::anyhow!(
            "bar state didn't get ops"
        )))
    }
}

/// `oxkite run` flag parsing — pure so tests pin the contract without
/// a display. `Ok(None)` = `--help` printed usage. Quirks preserved
/// from the hand-rolled loop: the LAST non-flag arg wins as the task,
/// flags missing a value degrade silently, `--set k=json` falls back
/// to a string when `v` isn't JSON.
fn parse_run_args(args: &[String]) -> oxkite_core::Result<Option<(SessionCfg, String)>> {
    let mut cfg = SessionCfg {
        provider_id: "openai-compat".into(),
        model: None,
        base_url: None,
        extra: serde_json::Map::new(),
    };
    let mut task: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "usage: oxkite run --model M [--base-url U] [--provider ID] \
                     [--vision] [--guide] [--set k=json] [--org ID] \
                     [--repo full/name] <task>\n  \
                     --guide     guide mode — annotate and explain, never actuate\n  \
                     --org/--repo  devin-cloud org id + repo pins (--repo repeats)\n  \
                     providers: openai-compat (default), acp:<name>, \
                     devin-cloud, gui-model"
                );
                return Ok(None);
            }
            "--provider" => {
                cfg.provider_id = args.get(i + 1).cloned().unwrap_or_default();
                i += 2;
            }
            "--model" => {
                cfg.model = args.get(i + 1).cloned();
                i += 2;
            }
            "--base-url" => {
                cfg.base_url = args.get(i + 1).cloned();
                i += 2;
            }
            "--vision" => {
                cfg.extra
                    .insert("vision".into(), serde_json::Value::Bool(true));
                i += 1;
            }
            "--guide" => {
                cfg.extra
                    .insert("mode".into(), serde_json::Value::String("guide".into()));
                i += 1;
            }
            "--set" => {
                // --set key=json-value — adapter extras escape hatch.
                if let Some(kv) = args.get(i + 1)
                    && let Some((k, v)) = kv.split_once('=')
                {
                    cfg.extra.insert(
                        k.into(),
                        serde_json::from_str(v).unwrap_or(serde_json::Value::String(v.into())),
                    );
                }
                i += 2;
            }
            "--org" => {
                // devin-cloud: org id (also DEVIN_ORG_ID env fallback).
                if let Some(o) = args.get(i + 1) {
                    cfg.extra
                        .insert("org".into(), serde_json::Value::String(o.clone()));
                }
                i += 2;
            }
            "--repo" => {
                // devin-cloud: repeatable repo pin → extra["repos"] array.
                if let Some(r) = args.get(i + 1) {
                    let entry = cfg
                        .extra
                        .entry("repos")
                        .or_insert_with(|| serde_json::json!([]));
                    if let Some(arr) = entry.as_array_mut() {
                        arr.push(serde_json::Value::String(r.clone()));
                    }
                }
                i += 2;
            }
            other => {
                task = Some(other.to_string());
                i += 1;
            }
        }
    }
    let task = task.ok_or_else(|| oxkite_core::Error::Provider("no task given".into()))?;
    Ok(Some((cfg, task)))
}

/// `oxkite run --model M [--base-url U] [--vision] [--provider ID] <task>`
/// — WI-6's minimal CLI. Flag parsing stays hand-rolled until the CLI
/// surface is worth a real parser.
fn cmd_run(args: &[String]) -> oxkite_core::Result<()> {
    let Some((cfg, task)) = parse_run_args(args)? else {
        return Ok(());
    };
    run_with_display(cfg, task)
}

/// Session host: a usable display → GPUI overlay windows own the main
/// thread and the session loop runs on a spawned thread; headless →
/// `NullOverlay` + the `overlay:false` flag (overlay-availability ADR).
fn run_with_display(cfg: SessionCfg, task: String) -> oxkite_core::Result<()> {
    let displays = computer::displays().unwrap_or_default();
    let backend = session_overlay_backend();

    if let Some(_backend) = backend.filter(|_| !displays.is_empty()) {
        let (overlay, rx) = ui::overlay::GpuiOverlay::channel();
        let (done_tx, done_rx) = std::sync::mpsc::channel::<oxkite_core::Result<()>>();
        std::thread::spawn(move || {
            let _ = done_tx.send(run_session(cfg, task, overlay));
        });
        // GPUI owns the main thread; open_overlay spawns the drainer +
        // per-display windows inside the app. A poller quits the app
        // when the session finishes (overlay windows never close by
        // themselves).
        let result = std::sync::Arc::new(std::sync::Mutex::new(None));
        let result2 = result.clone();
        let backend = backend.unwrap();
        let displays2 = displays;
        gpui_platform::application()
            .with_quit_mode(gpui::QuitMode::LastWindowClosed)
            .run(move |cx: &mut gpui::App| {
                match ui::overlay::window::open_overlay(cx, displays2, backend, rx) {
                    // GPUI Tasks cancel on drop — the surface must
                    // outlive the run callback; forget keeps drainer +
                    // ticker alive for the app's lifetime.
                    Ok(surface) => std::mem::forget(surface),
                    Err(e) => tracing::warn!("overlay open failed: {e}"),
                }
                cx.spawn(async move |cx| {
                    loop {
                        match done_rx.try_recv() {
                            Ok(r) => {
                                *result2.lock().unwrap() = Some(r);
                                cx.update(|cx| cx.quit());
                                break;
                            }
                            Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                            Err(std::sync::mpsc::TryRecvError::Empty) => {
                                cx.background_executor()
                                    .timer(std::time::Duration::from_millis(300))
                                    .await;
                            }
                        }
                    }
                })
                .detach();
            });
        // App exited — the poller stashed the session result if it
        // finished; a bare window-close ends the process quietly.
        match result.lock().unwrap().take() {
            Some(r) => r,
            None => {
                tracing::warn!("overlay closed before session end");
                Ok(())
            }
        }
    } else {
        tracing::warn!("overlay:false — no usable display, degraded to NullOverlay");
        run_session(cfg, task, ui::NullOverlay)
    }
}

/// `oxkite overlay-probe` — opens the overlay, feeds annotate/emphasis/
/// indicator ops, waits 700ms, asserts the scene received them, quits.
/// Exit 0 = overlay stack works on this display.
fn overlay_probe() -> oxkite_core::Result<()> {
    use std::sync::{Arc, Mutex};
    let displays = computer::displays().unwrap_or_default();
    if displays.is_empty() {
        return Err(oxkite_core::Error::Unsupported("no displays".into()));
    }
    let backend = session_overlay_backend()
        .ok_or_else(|| oxkite_core::Error::Unsupported("no overlay backend".into()))?;
    let (overlay, rx) = ui::overlay::GpuiOverlay::channel();
    let proof = Arc::new(Mutex::new((0usize, false)));
    let proof2 = proof.clone();
    gpui_platform::application()
        .with_quit_mode(gpui::QuitMode::LastWindowClosed)
        .run(move |cx: &mut gpui::App| {
            let surface = match ui::overlay::window::open_overlay(cx, displays, backend, rx) {
                Ok(s) => s,
                Err(e) => {
                    tracing::warn!("open_overlay: {e}");
                    cx.quit();
                    return;
                }
            };
            let scene = surface.scene.clone();
            std::mem::forget(surface); // drainer+ticker live for app life
            cx.spawn(async move |cx| {
                use oxkite_core::action::{AnnotateArgs, AnnotateKind, Target};
                let arg = AnnotateArgs {
                    kind: AnnotateKind::Circle,
                    target: Target::Point {
                        display_id: 0,
                        x: 100,
                        y: 100,
                    },
                    ttl_ms: Some(1500),
                    text: Some("oxkite-overlay".into()),
                };
                overlay.annotate(&arg).await.ok();
                overlay
                    .emphasize(&Target::Point {
                        display_id: 0,
                        x: 200,
                        y: 200,
                    })
                    .await
                    .ok();
                overlay
                    .set_actuating(Some(&Target::Point {
                        display_id: 0,
                        x: 300,
                        y: 300,
                    }))
                    .await
                    .ok();
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(700))
                    .await;
                let alive = overlay.available();
                cx.update(|app| {
                    *proof2.lock().unwrap() = (scene.read(app).annotations().len(), alive);
                });
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    let (n, alive) = *proof.lock().unwrap();
    eprintln!("overlay-probe: annotations in scene = {n}, channel alive = {alive}");
    if n == 1 && alive {
        Ok(())
    } else {
        Err(oxkite_core::Error::Other(anyhow::anyhow!(
            "scene didn't get ops"
        )))
    }
}

/// `oxkite sessions list|show <id>` — recall over the session journal
/// (session-memory ADR). File I/O only — no display needed.
fn cmd_sessions(rest: &[String]) {
    let dir = memory::sessions_dir();
    match rest.first().map(String::as_str).unwrap_or("list") {
        "-h" | "--help" | "help" => {
            println!(
                "usage: oxkite sessions [list|show <id>]\n\
                 \n\
                 \x20 list            list recent session journals (default)\n\
                 \x20 show <id>       replay a session journal\n\
                 \x20 journals live in the platform data dir\n\
                 \x20 ($XDG_DATA_HOME/oxkite/sessions overrides everywhere):\n\
                 \x20   linux   ~/.local/share/oxkite/sessions\n\
                 \x20   windows %LOCALAPPDATA%\\oxkite\\sessions\n\
                 \x20   macos   ~/.local/share/oxkite/sessions"
            );
        }
        "list" => {
            for m in memory::list_sessions(&dir) {
                println!(
                    "{}  {:<14}  {:<8}  {}",
                    m.id,
                    m.provider_id,
                    m.final_status.as_deref().unwrap_or("…"),
                    m.task
                );
            }
        }
        "show" => {
            let id = rest.get(1).map(String::as_str).unwrap_or_default();
            match memory::read_session(&dir, id) {
                Some(raw) => {
                    for line in raw.lines() {
                        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
                            continue;
                        };
                        match v.get("kind").and_then(|k| k.as_str()) {
                            Some("chunk") | Some("status") | Some("warn") | Some("ask") => {
                                if let Some(t) = v.get("text").and_then(|t| t.as_str()) {
                                    let k = v.get("kind").and_then(|k| k.as_str()).unwrap();
                                    match k {
                                        "chunk" => println!("{t}"),
                                        other => println!("[{other}] {t}"),
                                    }
                                }
                            }
                            Some("header") => {
                                if let Some(h) = v
                                    .get("text")
                                    .and_then(|t| t.as_str())
                                    .and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok())
                                {
                                    let task = h.get("task").and_then(|t| t.as_str()).unwrap_or("");
                                    let prov =
                                        h.get("provider_id").and_then(|t| t.as_str()).unwrap_or("");
                                    println!("— task: {task} ({prov})");
                                }
                            }
                            Some("footer") => {
                                let st = v
                                    .get("final_status")
                                    .and_then(|t| t.as_str())
                                    .unwrap_or("?");
                                println!("— ended: {st}");
                            }
                            _ => {}
                        }
                    }
                }
                None => {
                    eprintln!("session {id} not found in {}", dir.display());
                    std::process::exit(1);
                }
            }
        }
        other => {
            eprintln!("sessions: unknown subcommand {other} — expected list|show");
            std::process::exit(2);
        }
    }
}

fn run_session(
    cfg: SessionCfg,
    task: String,
    overlay: impl Overlay + 'static,
) -> oxkite_core::Result<()> {
    let computer = HostComputer::detect();
    let events = computer.input_events().transpose()?;
    run_session_parts(
        cfg,
        task,
        overlay,
        session::ConsoleSink,
        computer,
        session::SessionInput {
            events,
            texts: None,
        },
    )
}

/// Session with an injected sink + events receiver — the bar shell's
/// path (bar owns the input-events leg; the session borrows a proxy).
pub fn run_session_with_sink(
    cfg: SessionCfg,
    task: String,
    overlay: impl Overlay + 'static,
    sink: impl session::UiSink + 'static,
    input: session::SessionInput,
) -> oxkite_core::Result<()> {
    run_session_parts(cfg, task, overlay, sink, HostComputer::detect(), input)
}

/// Provider-id → adapter dispatch. Pure construction (no session
/// started) so tests cover every arm without a runtime.
fn build_provider(cfg: &SessionCfg) -> oxkite_core::Result<Box<dyn Provider>> {
    Ok(match cfg.provider_id.as_str() {
        "openai-compat" => Box::new(provider::compat::CompatProvider),
        id if id == "acp" || id.starts_with("acp:") => {
            Box::new(provider::acp::AcpProvider::new(cfg)?)
        }
        "devin-cloud" => Box::new(provider::devin_cloud::DevinCloudProvider),
        "gui-model" => Box::new(provider::guimodel::GuiModelProvider),
        other => {
            return Err(oxkite_core::Error::Unsupported(format!(
                "provider {other} not implemented"
            )));
        }
    })
}

fn run_session_parts(
    cfg: SessionCfg,
    task: String,
    overlay: impl Overlay + 'static,
    ui: impl session::UiSink + 'static,
    computer: HostComputer,
    input: session::SessionInput,
) -> oxkite_core::Result<()> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| oxkite_core::Error::Other(e.into()))?;
    rt.block_on(async move {
        let provider = build_provider(&cfg)?;
        let vision = cfg
            .extra
            .get("vision")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        // Fail closed: an unparseable mode is an error — silently
        // defaulting to Do would arm actuation on a typo.
        let mode = match cfg.extra.get("mode") {
            Some(v) => {
                serde_json::from_value::<oxkite_core::SessionMode>(v.clone()).map_err(|_| {
                    oxkite_core::Error::Provider(format!(
                        "unrecognized mode {v} — expected \"do\" or \"guide\""
                    ))
                })?
            }
            None => oxkite_core::SessionMode::Do,
        };
        let instructions = instructions::resolve_instructions(
            &std::env::current_dir().unwrap_or_else(|_| ".".into()),
        );
        let mut cfg = cfg;
        if !instructions.is_empty() {
            cfg.extra
                .entry("instructions")
                .or_insert(serde_json::Value::String(instructions));
        }
        let (provider_id, model) = (cfg.provider_id.clone(), cfg.model.clone());
        let session = provider.start(cfg).await?;
        let ui = memory::MemorySink::wrap(ui, &task, &provider_id, model.as_deref());
        let mut lo =
            session::SessionLoop::new(computer, overlay, session, input, ui, vision, mode)?;
        let status = lo.run(&task).await?;
        eprintln!("[done] {status:?}");
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parse_defaults_and_task() {
        let (cfg, task) = parse_run_args(&args(&["--model", "m1", "do the thing"]))
            .unwrap()
            .unwrap();
        assert_eq!(cfg.provider_id, "openai-compat");
        assert_eq!(cfg.model.as_deref(), Some("m1"));
        assert_eq!(task, "do the thing");
        assert!(!cfg.extra.contains_key("vision"));
        assert!(!cfg.extra.contains_key("mode"));
    }

    #[test]
    fn parse_provider_base_url_vision_guide() {
        let (cfg, task) = parse_run_args(&args(&[
            "--provider",
            "gui-model",
            "--base-url",
            "http://x/v1",
            "--vision",
            "--guide",
            "t",
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(cfg.provider_id, "gui-model");
        assert_eq!(cfg.base_url.as_deref(), Some("http://x/v1"));
        assert_eq!(cfg.extra["vision"], serde_json::json!(true));
        assert_eq!(cfg.extra["mode"], serde_json::json!("guide"));
        assert_eq!(task, "t");
    }

    #[test]
    fn parse_set_json_and_string_fallback() {
        let (cfg, _) = parse_run_args(&args(&[
            "--set",
            "poll_ms=250",
            "--set",
            "title=hello world",
            "--set",
            "flag=true",
            "t",
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(cfg.extra["poll_ms"], serde_json::json!(250));
        assert_eq!(cfg.extra["title"], serde_json::json!("hello world"));
        assert_eq!(cfg.extra["flag"], serde_json::json!(true));
    }

    #[test]
    fn parse_repo_accumulates_and_org_sets() {
        let (cfg, _) = parse_run_args(&args(&[
            "--org", "org-1", "--repo", "a/b", "--repo", "c/d", "t",
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(cfg.extra["org"], serde_json::json!("org-1"));
        assert_eq!(cfg.extra["repos"], serde_json::json!(["a/b", "c/d"]));
    }

    #[test]
    fn parse_last_positional_wins() {
        let (_, task) = parse_run_args(&args(&["first", "second"]))
            .unwrap()
            .unwrap();
        assert_eq!(task, "second");
    }

    #[test]
    fn parse_missing_task_errors() {
        assert!(parse_run_args(&args(&["--model", "m"])).is_err());
        assert!(parse_run_args(&args(&[])).is_err());
    }

    #[test]
    fn parse_help_returns_none() {
        assert!(parse_run_args(&args(&["--help"])).unwrap().is_none());
        assert!(parse_run_args(&args(&["-h"])).unwrap().is_none());
    }

    #[test]
    fn build_provider_covers_all_arms() {
        for id in ["openai-compat", "devin-cloud", "gui-model"] {
            let cfg = SessionCfg {
                provider_id: id.into(),
                ..Default::default()
            };
            assert!(build_provider(&cfg).is_ok(), "{id} must construct");
        }
        let cfg = SessionCfg {
            provider_id: "acp:devin".into(),
            ..Default::default()
        };
        assert!(build_provider(&cfg).is_ok(), "acp:<name> must construct");
    }

    #[test]
    fn build_provider_unknown_and_bad_acp_error() {
        let cfg = SessionCfg {
            provider_id: "nope".into(),
            ..Default::default()
        };
        let err = build_provider(&cfg).err().unwrap();
        assert!(matches!(err, oxkite_core::Error::Unsupported(_)), "{err}");
        assert!(err.to_string().contains("nope"));

        // Bare `acp` has no registry name; `acp:nope` isn't registered.
        for id in ["acp", "acp:nope"] {
            let cfg = SessionCfg {
                provider_id: id.into(),
                ..Default::default()
            };
            assert!(build_provider(&cfg).is_err(), "{id} must fail");
        }
    }
}
