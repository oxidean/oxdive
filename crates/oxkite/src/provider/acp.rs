//! ACP provider adapter — spawns a foreign agent (`devin acp`,
//! `claude-agent-acp`, `gemini --acp`, ...) as a JSON-RPC subprocess and
//! hands it our computer tools via the `mcpServers` descriptor pointing at
//! `oxkite mcp-serve` (`acp-tool-surface`, `acp-registry`,
//! `acp-review-channel`, `acp-update-mapping` ADRs).
//!
//! Wire pinned to protocol v1 (`v2` is `unstable_protocol_v2`). The agent
//! owns its tool loop; `Prompt.results`/`observation` are ignored — the
//! agent pulls perception through the MCP tools.

use std::path::PathBuf;
use std::sync::Mutex;

use agent_client_protocol::role::HasPeer;
use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::util::MatchDispatch;
use agent_client_protocol::v1::schema::{
    CancelNotification, ContentBlock, InitializeRequest, McpServer, McpServerStdio,
    NewSessionRequest, PermissionOptionKind, RequestPermissionOutcome, RequestPermissionRequest,
    RequestPermissionResponse, SelectedPermissionOutcome, SessionNotification, SessionUpdate,
};
use agent_client_protocol::v1::{ActiveSession, SessionMessage, SessionSetup};
use agent_client_protocol::{AcpAgent, AcpAgentConfig, Agent, Client};
use async_trait::async_trait;
use oxkite_core::action::Action;
use oxkite_core::provider::{Event, Prompt, Provider, Session, SessionCfg, SessionStatus};
use oxkite_core::session_mode::SessionMode;
use tokio::sync::mpsc;
use tracing::debug;

/// Built-in agent registry — `acp:<name>` resolves here. `--set` escapes
/// override command/args (`acp-registry` ADR).
const AGENT_TABLE: &[(&str, &str, &[&str])] = &[
    ("devin", "devin", &["acp"]),
    ("hermes", "hermes", &["acp"]),
    ("claude", "claude-agent-acp", &[]),
    ("gemini", "gemini", &["--acp"]),
    ("codex", "codex-acp", &[]),
];

/// Registered agent names for error text / tests.
pub fn agent_names() -> Vec<&'static str> {
    AGENT_TABLE.iter().map(|(n, ..)| *n).collect()
}

/// Resolve `acp:<name>` (+ `cfg.extra` escapes) into a spawn config.
pub fn resolve_agent(provider_id: &str, cfg: &SessionCfg) -> oxkite_core::Result<AcpAgentConfig> {
    let name = provider_id
        .strip_prefix("acp:")
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            oxkite_core::Error::Provider(format!(
                "provider {provider_id:?} needs a registry name — acp:<{}>",
                agent_names().join("|")
            ))
        })?;
    let (cmd, args): (String, Vec<String>) = match AGENT_TABLE.iter().find(|(n, ..)| *n == name) {
        Some((_, cmd, args)) => (
            cmd.to_string(),
            args.iter().map(|s| s.to_string()).collect(),
        ),
        None => {
            return Err(oxkite_core::Error::Provider(format!(
                "unknown acp agent {name:?} — registry: {}",
                agent_names().join(", ")
            )));
        }
    };
    let command = cfg
        .extra
        .get("acp.command")
        .and_then(|v| v.as_str())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(cmd));
    let args = match cfg.extra.get("acp.args") {
        Some(v) => serde_json::from_value::<Vec<String>>(v.clone()).map_err(|_| {
            oxkite_core::Error::Provider(format!("acp.args must be a string array, got {v}"))
        })?,
        None => args,
    };
    let mut agent = AcpAgentConfig::new(command).args(args);
    if let Some(env) = cfg.extra.get("acp.env").and_then(|v| v.as_object()) {
        for (k, v) in env {
            if let Some(val) = v.as_str() {
                agent = agent.env(k, val);
            }
        }
    }
    Ok(agent)
}

/// Commands from the `Session` handle into the connection pump task.
enum Cmd {
    Prompt(String),
    Steer(String),
    Cancel,
}

/// ACP provider — one spawned agent per session.
pub struct AcpProvider {
    agent: AcpAgentConfig,
    mcp_tools: bool,
}

impl AcpProvider {
    pub fn new(cfg: &SessionCfg) -> oxkite_core::Result<Self> {
        Ok(Self {
            agent: resolve_agent(&cfg.provider_id, cfg)?,
            mcp_tools: cfg
                .extra
                .get("mcp_tools")
                .and_then(|v| v.as_bool())
                .unwrap_or(true),
        })
    }

    /// `mcpServers` descriptor — the agent spawns `oxkite mcp-serve` as a
    /// sibling process. `command` resolves to the current exe so dev
    /// builds and installed builds both work.
    fn mcp_servers(&self, review: &str) -> Vec<McpServer> {
        if !self.mcp_tools {
            return vec![];
        }
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("oxkite"));
        let mut s = McpServerStdio::new("oxkite", exe);
        s.args = vec!["mcp-serve".into(), "--review".into(), review.into()];
        vec![McpServer::Stdio(s)]
    }
}

#[async_trait]
impl Provider for AcpProvider {
    async fn start(&self, cfg: SessionCfg) -> oxkite_core::Result<Box<dyn Session>> {
        let review = cfg
            .extra
            .get("mcp_review")
            .and_then(|v| v.as_str())
            .unwrap_or("deny")
            .to_string();
        let mode = match cfg.extra.get("mode") {
            Some(v) => serde_json::from_value::<SessionMode>(v.clone()).map_err(|_| {
                oxkite_core::Error::Provider(format!(
                    "unrecognized mode {v} — expected \"do\" or \"guide\""
                ))
            })?,
            None => SessionMode::Do,
        };
        let _ = mode; // mode affects OUR loop's actuation, not the agent's

        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel::<Cmd>();
        let (event_tx, event_rx) = mpsc::channel::<Event>(64);
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();

        let agent = AcpAgent::new(self.agent.clone());
        let mcp_servers = self.mcp_servers(&review);
        let cwd = std::env::current_dir().map_err(|e| oxkite_core::Error::Other(e.into()))?;

        let err_tx = event_tx.clone();
        tokio::spawn(async move {
            let r = Client
                .v1()
                .name("oxkite")
                .connect_with(agent, async |cx| {
                    cx.send_request(InitializeRequest::new(ProtocolVersion::V1))
                        .block_task()
                        .await?;
                    let mut req = NewSessionRequest::new(cwd);
                    req.mcp_servers = mcp_servers;
                    let SessionSetup { session, .. } = cx
                        .build_session_from(req)
                        .block_task()
                        .start_session()
                        .await?;
                    let _ = ready_tx.send(session.session_id().clone().to_string());
                    pump(session, cmd_rx, event_tx).await
                })
                .await;
            if let Err(e) = r {
                let _ = err_tx
                    .send(Event::Error(format!("acp connection: {e}")))
                    .await;
            }
        });

        match tokio::time::timeout(std::time::Duration::from_secs(30), ready_rx).await {
            Ok(Ok(id)) => debug!(session_id = %id, "acp session up"),
            Ok(Err(_)) => {
                return Err(oxkite_core::Error::Provider(
                    "acp agent exited before session/new completed".into(),
                ));
            }
            Err(_) => {
                return Err(oxkite_core::Error::Provider(
                    "acp handshake timed out after 30s — agent never completed session/new".into(),
                ));
            }
        }
        Ok(Box::new(AcpSession {
            cmd_tx,
            events: Mutex::new(Some(event_rx)),
        }))
    }
}

/// The connection pump — owns `ActiveSession` inside the `connect_with`
/// scope (its runners die with the connection). Commands arrive on
/// `cmd_rx`; updates leave on `event_tx`.
async fn pump<'runner, Link: HasPeer<Agent>>(
    mut session: ActiveSession<'runner, Link>,
    mut cmd_rx: mpsc::UnboundedReceiver<Cmd>,
    event_tx: mpsc::Sender<Event>,
) -> Result<(), agent_client_protocol::Error> {
    // Turn bookkeeping: a `session/prompt` yields exactly one
    // `PromptResponse`. After steer/cancel the cancelled turn's response
    // still arrives — suppress it so a stale Done/Error can't terminate
    // the SessionLoop under the steered prompt.
    let mut in_flight = 0usize;
    let mut suppress = 0usize;
    loop {
        tokio::select! {
            cmd = cmd_rx.recv() => match cmd {
                Some(Cmd::Prompt(text)) => {
                    session.send_prompt(text)?;
                    in_flight += 1;
                }
                Some(Cmd::Steer(text)) => {
                    // steer = cancel + re-prompt (`acp-update-mapping`: the
                    // wire has no mid-turn edit; prompt-while-running is not
                    // guaranteed by v1 agents).
                    if in_flight > 0 {
                        suppress += 1;
                        session.connection().send_notification_to(
                            Agent,
                            CancelNotification::new(session.session_id().clone()),
                        )?;
                    }
                    session.send_prompt(text)?;
                    in_flight += 1;
                }
                Some(Cmd::Cancel) => {
                    if in_flight > 0 {
                        suppress += 1;
                    }
                    session.connection().send_notification_to(
                        Agent,
                        CancelNotification::new(session.session_id().clone()),
                    )?;
                }
                None => {
                    session.connection().send_notification_to(
                        Agent,
                        CancelNotification::new(session.session_id().clone()),
                    )?;
                    return Ok(());
                }
            },
            msg = session.read_update() => match msg {
                Ok(SessionMessage::Message(d)) => {
                    handle_dispatch(d, &event_tx).await?;
                }
                Ok(SessionMessage::PromptResponse(Ok(resp))) => {
                    in_flight = in_flight.saturating_sub(1);
                    if suppress > 0 {
                        suppress -= 1;
                        continue;
                    }
                    let _ = event_tx
                        .send(Event::Done {
                            summary: format!("stop_reason={:?}", resp.stop_reason),
                        })
                        .await;
                }
                Ok(SessionMessage::PromptResponse(Err(e))) => {
                    in_flight = in_flight.saturating_sub(1);
                    if suppress > 0 {
                        suppress -= 1;
                        continue;
                    }
                    let _ = event_tx
                        .send(Event::Error(format!("prompt: {e}")))
                        .await;
                }
                Ok(_) => {}
                Err(e) => {
                    let _ = event_tx
                        .send(Event::Error(format!("update stream: {e}")))
                        .await;
                    return Ok(());
                }
            },
        }
    }
}

/// Route one inbound dispatch — `session/update` notifications map to
/// `Event`s; `session/request_permission` auto-denies (our `Event::
/// Permission` carries no responder channel yet — visibility only).
async fn handle_dispatch(
    dispatch: agent_client_protocol::v1::Dispatch,
    event_tx: &mpsc::Sender<Event>,
) -> Result<(), agent_client_protocol::Error> {
    MatchDispatch::new(dispatch.into_raw())
        .if_notification(async |notif: SessionNotification| {
            for ev in map_update(notif.update) {
                let _ = event_tx.send(ev).await;
            }
            Ok(())
        })
        .await
        .if_request(async |req: RequestPermissionRequest, responder| {
            // Respond FIRST — a stalled event channel must never leave
            // the agent hanging on its permission reply.
            let outcome = req
                .options
                .iter()
                .find(|o| {
                    matches!(
                        o.kind,
                        PermissionOptionKind::RejectOnce | PermissionOptionKind::RejectAlways
                    )
                })
                .map(|o| {
                    RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(
                        o.option_id.clone(),
                    ))
                })
                .unwrap_or(RequestPermissionOutcome::Cancelled);
            responder.respond(RequestPermissionResponse::new(outcome))?;
            for ev in permission_events(&req) {
                let _ = event_tx.send(ev).await;
            }
            Ok(())
        })
        .await
        .otherwise_ignore()
}

/// `session/update` → `Event` mapping (`acp-update-mapping` ADR). A free
/// function so tests feed canned updates hermetically.
fn map_update(update: SessionUpdate) -> Vec<Event> {
    match update {
        SessionUpdate::AgentMessageChunk(chunk) => match chunk.content {
            ContentBlock::Text(t) => vec![Event::Chunk(t.text)],
            _ => vec![],
        },
        SessionUpdate::AgentThoughtChunk(chunk) => match chunk.content {
            ContentBlock::Text(t) => vec![Event::Chunk(format!("∴ {}", t.text))],
            _ => vec![],
        },
        SessionUpdate::ToolCall(tc) => vec![
            Event::Status(SessionStatus::Acting),
            Event::Chunk(format!("🔧 {}", tc.title)),
        ],
        SessionUpdate::ToolCallUpdate(u) => u
            .fields
            .title
            .map(|t| vec![Event::Chunk(format!("🔧 {t}"))])
            .unwrap_or_default(),
        SessionUpdate::Plan(p) => vec![Event::Chunk(format!("plan: {} entries", p.entries.len()))],
        _ => vec![],
    }
}

/// Surface the agent's permission request to the UI (visibility only —
/// the wire response is auto-deny).
fn permission_events(req: &RequestPermissionRequest) -> Vec<Event> {
    let title = req
        .tool_call
        .fields
        .title
        .clone()
        .unwrap_or_else(|| "agent tool call".into());
    vec![
        Event::Status(SessionStatus::Paused),
        Event::Permission {
            action: Box::new(Action::AskUser {
                question: format!("agent requests permission: {title}"),
            }),
            reason: "auto-denied — acp permission replies carry no UI channel yet".into(),
        },
    ]
}

struct AcpSession {
    cmd_tx: mpsc::UnboundedSender<Cmd>,
    events: Mutex<Option<mpsc::Receiver<Event>>>,
}

#[async_trait]
impl Session for AcpSession {
    async fn prompt(&self, prompt: Prompt) -> oxkite_core::Result<()> {
        // `results`/`observation` are ignored — the agent pulls perception
        // through the MCP tools (`acp-perception-model` ADR).
        self.cmd_tx
            .send(Cmd::Prompt(prompt.text))
            .map_err(|_| oxkite_core::Error::Provider("acp connection closed".into()))
    }

    async fn steer(&self, text: String) -> oxkite_core::Result<()> {
        self.cmd_tx
            .send(Cmd::Steer(text))
            .map_err(|_| oxkite_core::Error::Provider("acp connection closed".into()))
    }

    async fn cancel(&self) -> oxkite_core::Result<()> {
        self.cmd_tx
            .send(Cmd::Cancel)
            .map_err(|_| oxkite_core::Error::Provider("acp connection closed".into()))
    }

    fn take_events(&mut self) -> Option<mpsc::Receiver<Event>> {
        self.events.get_mut().ok()?.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cfg_with(extra: serde_json::Value) -> SessionCfg {
        SessionCfg {
            provider_id: "acp:devin".into(),
            extra: extra.as_object().cloned().unwrap_or_default(),
            ..Default::default()
        }
    }

    #[test]
    fn registry_lists_agents() {
        assert!(agent_names().contains(&"devin"));
        assert!(agent_names().contains(&"claude"));
    }

    #[test]
    fn bare_acp_errors_listing_names() {
        let err = resolve_agent("acp", &SessionCfg::default()).unwrap_err();
        assert!(err.to_string().contains("acp:<"), "{err}");
        assert!(err.to_string().contains("devin"), "{err}");
    }

    #[test]
    fn unknown_agent_errors_with_registry() {
        let err = resolve_agent("acp:nope", &SessionCfg::default()).unwrap_err();
        assert!(err.to_string().contains("unknown acp agent"), "{err}");
    }

    #[test]
    fn set_escape_overrides_command_and_args() {
        let cfg = cfg_with(json!({"acp.command": "/tmp/x-agent", "acp.args": ["--serve"]}));
        let a = resolve_agent("acp:devin", &cfg).unwrap();
        assert_eq!(a.command(), &PathBuf::from("/tmp/x-agent"));
        assert_eq!(a.arguments(), &["--serve".to_string()]);
    }

    #[test]
    fn default_table_args_used() {
        let a = resolve_agent("acp:devin", &SessionCfg::default()).unwrap();
        assert_eq!(a.command(), &PathBuf::from("devin"));
        assert_eq!(a.arguments(), &["acp".to_string()]);
    }

    #[test]
    fn mcp_descriptor_points_at_mcp_serve() {
        let p = AcpProvider::new(&cfg_with(json!({}))).unwrap();
        let servers = p.mcp_servers("deny");
        assert_eq!(servers.len(), 1);
        let McpServer::Stdio(s) = &servers[0] else {
            panic!("expected stdio server");
        };
        assert_eq!(s.name, "oxkite");
        assert!(s.args.contains(&"mcp-serve".to_string()));
        assert!(s.args.contains(&"deny".to_string()));
    }

    #[test]
    fn mcp_tools_false_omits_descriptor() {
        let cfg = cfg_with(json!({"mcp_tools": false}));
        let p = AcpProvider::new(&cfg).unwrap();
        assert!(p.mcp_servers("deny").is_empty());
    }

    #[test]
    fn agent_message_chunk_maps_to_chunk_event() {
        let update: SessionUpdate = serde_json::from_value(json!({
            "sessionUpdate": "agent_message_chunk",
            "content": {"type": "text", "text": "hello"}
        }))
        .unwrap();
        let evs = map_update(update);
        assert_eq!(evs.len(), 1);
        match &evs[0] {
            Event::Chunk(t) => assert_eq!(t, "hello"),
            other => panic!("expected Chunk, got {other:?}"),
        }
    }

    #[test]
    fn tool_call_maps_to_acting_plus_chunk() {
        let update: SessionUpdate = serde_json::from_value(json!({
            "sessionUpdate": "tool_call",
            "toolCallId": "tc1",
            "title": "Run ls",
            "kind": "execute",
            "status": "pending"
        }))
        .unwrap();
        let evs = map_update(update);
        assert_eq!(evs.len(), 2);
        assert!(matches!(evs[0], Event::Status(SessionStatus::Acting)));
    }

    /// Live smoke — env-gated: `OXKITE_ACP_AGENT=/path/to/agent
    /// OXKITE_ACP_AGENT_ARGS="acp" cargo test -p oxkite -- --ignored
    /// acp_live_smoke`. Spawns the agent, runs session/new with our
    /// mcpServers descriptor, prompts, asserts a first update.
    #[tokio::test]
    #[ignore]
    async fn acp_live_smoke() {
        let Ok(cmd) = std::env::var("OXKITE_ACP_AGENT") else {
            eprintln!("OXKITE_ACP_AGENT unset — skipping");
            return;
        };
        let args: Vec<String> = std::env::var("OXKITE_ACP_AGENT_ARGS")
            .unwrap_or_default()
            .split_whitespace()
            .map(str::to_string)
            .collect();
        let cfg = SessionCfg {
            provider_id: "acp:devin".into(),
            extra: serde_json::json!({"acp.command": cmd, "acp.args": args})
                .as_object()
                .cloned()
                .unwrap_or_default(),
            ..Default::default()
        };
        let provider = AcpProvider::new(&cfg).unwrap();
        let mut session = provider.start(cfg).await.unwrap();
        let mut events = session.take_events().unwrap();
        session
            .prompt(oxkite_core::provider::Prompt {
                text: "Reply with the word ok.".into(),
                observation: None,
                results: None,
            })
            .await
            .unwrap();
        let first = tokio::time::timeout(std::time::Duration::from_secs(60), events.recv())
            .await
            .expect("timed out waiting for first acp event")
            .expect("event channel closed");
        eprintln!("first event: {first:?}");
    }

    /// Handshake failure path — an agent command that can't spawn must
    /// surface as `Err`, not hang or panic. The happy path stays
    /// env-gated (`acp_live_smoke`).
    #[tokio::test]
    async fn start_fails_when_agent_command_missing() {
        let cfg = cfg_with(json!({"acp.command": "/nonexistent/oxkite-test-agent"}));
        let provider = AcpProvider::new(&cfg).unwrap();
        let res =
            tokio::time::timeout(std::time::Duration::from_secs(10), provider.start(cfg)).await;
        match res {
            Ok(Err(_)) => {}
            Ok(Ok(_)) => panic!("a dead agent must not start a session"),
            Err(_) => panic!("start() hung past 10s on an unspawnable agent"),
        }
    }

    #[test]
    fn unknown_update_maps_empty() {
        let update: SessionUpdate = serde_json::from_value(json!({
            "sessionUpdate": "current_mode_update",
            "currentModeId": "m1"
        }))
        .unwrap();
        assert!(map_update(update).is_empty());
    }
}
