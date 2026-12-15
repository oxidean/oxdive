// OxDive — cross-platform desktop agent (provider-agnostic SkyDive).
// Wiring only: module map per `context/decisions/crate-topology.md`.

mod computer;
mod mcp;
mod provider;
mod session;
mod ui;

use oxdive_core::overlay::Overlay;
use oxdive_core::provider::{Provider, SessionCfg};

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
        Some("overlay-probe") => {
            // Debug/test aid: open the overlay on the REAL main thread,
            // feed it ops, then quit. The display-gated test drives this
            // (GPUI's Linux app must run on thread 0 — inside `cargo
            // test` window creation on a test thread crashes natively).
            #[cfg(target_os = "linux")]
            {
                if let Err(e) = overlay_probe() {
                    eprintln!("overlay-probe failed: {e}");
                    std::process::exit(1);
                }
            }
            #[cfg(not(target_os = "linux"))]
            {
                eprintln!("overlay-probe: linux only");
                std::process::exit(2);
            }
        }
        _ => {
            // OXDIVE_PROBE=1 — print the detected substrate capabilities and
            // exit. Manual debugging aid until WI-0004 wires the real shell.
            #[cfg(target_os = "linux")]
            if std::env::var_os("OXDIVE_PROBE").is_some() {
                use oxdive_core::computer::Computer;
                let c = computer::LinuxComputer::detect();
                eprintln!("caps: {:?}", c.capabilities());
                eprintln!("pointer: {:?}", c.pointer_pos());
                eprintln!("input-events leg: {}", c.input_events().is_some());
                return;
            }
            ui::run_bar_placeholder();
        }
    }
}

/// `oxdive run --model M [--base-url U] [--vision] [--provider ID] <task>`
/// — WI-6's minimal CLI. Flag parsing stays hand-rolled until the CLI
/// surface is worth a real parser.
fn cmd_run(args: &[String]) -> oxdive_core::Result<()> {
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
                eprintln!(
                    "usage: oxdive run --model M [--base-url U] [--provider ID] \
                     [--vision] [--set k=json] <task>"
                );
                return Ok(());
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
            other => {
                task = Some(other.to_string());
                i += 1;
            }
        }
    }
    let task = task.ok_or_else(|| oxdive_core::Error::Provider("no task given".into()))?;

    run_with_display(cfg, task)
}

/// Session host: a usable display → GPUI overlay windows own the main
/// thread and the session loop runs on a spawned thread; headless →
/// `NullOverlay` + the `overlay:false` flag (overlay-availability ADR).
#[cfg(target_os = "linux")]
fn run_with_display(cfg: SessionCfg, task: String) -> oxdive_core::Result<()> {
    let probe = computer::linux::detect::probe();
    let displays = computer::linux::displays().unwrap_or_default();
    let backend = ui::overlay::window::backend_for(&probe.kind);

    if let Some(_backend) = backend.filter(|_| !displays.is_empty()) {
        let (overlay, rx) = ui::overlay::GpuiOverlay::channel();
        let (done_tx, done_rx) = std::sync::mpsc::channel::<oxdive_core::Result<()>>();
        std::thread::spawn(move || {
            let _ = done_tx.send(run_session(cfg, task, overlay));
        });
        // GPUI owns the main thread; open_overlay spawns the drainer +
        // per-display windows inside the app. A poller quits the app
        // when the session finishes (overlay windows never close by
        // themselves).
        let result = std::sync::Arc::new(std::sync::Mutex::new(None));
        let result2 = result.clone();
        let kind = probe.kind;
        let displays2 = displays;
        gpui_platform::application()
            .with_quit_mode(gpui::QuitMode::LastWindowClosed)
            .run(move |cx: &mut gpui::App| {
                match ui::overlay::window::open_overlay(cx, displays2, kind, rx) {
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

#[cfg(not(target_os = "linux"))]
fn run_with_display(_cfg: SessionCfg, _task: String) -> oxdive_core::Result<()> {
    Err(oxdive_core::Error::Unsupported(
        "sessions are Linux-only until WI-0011/0014 land the substrate".into(),
    ))
}

/// `oxdive overlay-probe` — opens the overlay, feeds annotate/emphasis/
/// indicator ops, waits 700ms, asserts the scene received them, quits.
/// Exit 0 = overlay stack works on this display.
#[cfg(target_os = "linux")]
fn overlay_probe() -> oxdive_core::Result<()> {
    use std::sync::{Arc, Mutex};
    let displays = computer::linux::displays().unwrap_or_default();
    if displays.is_empty() {
        return Err(oxdive_core::Error::Unsupported("no displays".into()));
    }
    let kind = computer::linux::detect::probe().kind;
    let (overlay, rx) = ui::overlay::GpuiOverlay::channel();
    let proof = Arc::new(Mutex::new((0usize, false)));
    let proof2 = proof.clone();
    gpui_platform::application()
        .with_quit_mode(gpui::QuitMode::LastWindowClosed)
        .run(move |cx: &mut gpui::App| {
            let surface = match ui::overlay::window::open_overlay(cx, displays, kind, rx) {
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
                use oxdive_core::action::{AnnotateArgs, AnnotateKind, Target};
                let arg = AnnotateArgs {
                    kind: AnnotateKind::Circle,
                    target: Target::Point {
                        display_id: 0,
                        x: 100,
                        y: 100,
                    },
                    ttl_ms: Some(1500),
                    text: Some("oxdive-overlay".into()),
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
        Err(oxdive_core::Error::Other(anyhow::anyhow!(
            "scene didn't get ops"
        )))
    }
}

#[cfg(target_os = "linux")]
fn run_session(
    cfg: SessionCfg,
    task: String,
    overlay: impl Overlay + 'static,
) -> oxdive_core::Result<()> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| oxdive_core::Error::Other(e.into()))?;
    rt.block_on(async move {
        let computer = computer::LinuxComputer::detect();
        let events = computer.input_events().transpose()?;
        let provider: Box<dyn Provider> = match cfg.provider_id.as_str() {
            "openai-compat" => Box::new(provider::compat::CompatProvider),
            other => {
                return Err(oxdive_core::Error::Unsupported(format!(
                    "provider {other} not implemented"
                )));
            }
        };
        let vision = cfg
            .extra
            .get("vision")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let session = provider.start(cfg).await?;
        let mut lo = session::SessionLoop::new(
            computer,
            overlay,
            session,
            events,
            session::ConsoleSink,
            vision,
        )?;
        let status = lo.run(&task).await?;
        eprintln!("[done] {status:?}");
        Ok(())
    })
}
