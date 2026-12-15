// OxDive — cross-platform desktop agent (provider-agnostic SkyDive).
// Wiring only: module map per `context/decisions/crate-topology.md`.

mod computer;
mod mcp;
mod provider;
mod session;
mod ui;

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

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| oxdive_core::Error::Other(e.into()))?;
    rt.block_on(run_session(cfg, task))
}

async fn run_session(cfg: SessionCfg, task: String) -> oxdive_core::Result<()> {
    #[cfg(not(target_os = "linux"))]
    return Err(oxdive_core::Error::Unsupported(
        "sessions are Linux-only until WI-0011/0014 land the substrate".into(),
    ));
    #[cfg(target_os = "linux")]
    {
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
            ui::NullOverlay,
            session,
            events,
            session::ConsoleSink,
            vision,
        )?;
        let status = lo.run(&task).await?;
        eprintln!("[done] {status:?}");
        Ok(())
    }
}
