//! MCP computer-tools server (rmcp) — exposes OxDive's canonical tools
//! to ACP-spawned agents via `mcpServers`. WI-0008 lands the server;
//! this module is pre-shaped for promotion to `oxdive-mcp` (the crate
//! external agents will link) per `decisions/crate-topology.md`.

use std::sync::Arc;

use futures_util::future::BoxFuture;
use oxdive_core::action::{Action, ActionBatch, SCHEMA_VERSION};
use oxdive_core::computer::{Computer, ObserveHint};
use oxdive_core::executor::{ExecRecord, Executor};
use oxdive_core::overlay::Overlay;
use oxdive_core::safety::{GateRunner, ReviewRequest, SafetyGate};
use rmcp::RoleServer;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolResult, ContentBlock, ErrorData, Implementation, ProtocolVersion, ServerCapabilities,
    ServerConfig,
};
use rmcp::model::{ElicitRequestParams, ElicitationAction, ElicitationSchema};
use rmcp::service::Peer;
use rmcp::{ServerHandler, ServiceExt, tool, tool_handler, tool_router};
use serde::Deserialize;

/// How consequential actions resolve (`acp-review-channel` ADR).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReviewMode {
    /// Fail closed — consequential actions are never executed.
    #[default]
    Deny,
    /// Ask through the agent via MCP elicitation (timeout → deny).
    Elicit,
}

/// `computer` tool arguments — the canonical batch, verbatim.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ComputerArgs {
    /// Canonical action batch — same schema as the provider tool loop.
    pub actions: Vec<Action>,
    /// Batch schema version (optional; current assumed when omitted).
    #[serde(default)]
    pub schema_version: Option<u32>,
}

/// Shared tool-dispatch — hermetic over `Executor` generics so tests
/// drive it with `FakeComputer`.
///
/// Returns result rows for the tool response. Overlay actions are
/// dispatched through `Executor` like normal; `NullOverlay` reports the
/// delegated-mode error on its own.
/// Approval hook — `None` fails closed (deny). The elicit path wraps the
/// connected client's `elicitation/create` with a 60s timeout.
pub type ApproveHook<'a> =
    Option<&'a (dyn Fn(&ReviewRequest) -> BoxFuture<'static, bool> + Send + Sync + 'a)>;

/// Emit one result row per executed record (labels the original batch
/// index — `#i` matches the agent's call shape).
fn exec_rows(recs: &[ExecRecord], rows: &mut Vec<String>) {
    for rec in recs {
        match rec {
            ExecRecord::Executed {
                index, ok, error, ..
            } => rows.push(match error {
                Some(e) => format!("#{index}: error {e}"),
                None if !ok => format!("#{index}: failed"),
                None => format!("#{index}: ok"),
            }),
            ExecRecord::Control { index, action } => match action {
                Action::Done { summary } => rows.push(format!("#{index}: done — {summary}")),
                Action::AskUser { question } => rows.push(format!(
                    "#{index}: ask_user is not supported over MCP — question was: {question}"
                )),
                _ => {}
            },
            ExecRecord::NeedsReview { .. } => {}
        }
    }
}

pub async fn run_computer_tool<C: Computer, O: Overlay>(
    executor: &Executor<C, O>,
    gate: &std::sync::Mutex<SafetyGate>,
    review: ReviewMode,
    approve: ApproveHook<'_>,
    args: ComputerArgs,
) -> Vec<String> {
    let batch = ActionBatch {
        schema_version: args.schema_version.unwrap_or(SCHEMA_VERSION),
        actions: args.actions,
    };
    let records = executor.run_batch(&batch).await;
    // Same focused-app grant keying as the session loop
    // (`focused-app-*` ADRs) — queried only when held actions exist.
    let app = if records
        .iter()
        .any(|r| matches!(r, ExecRecord::NeedsReview { .. }))
    {
        executor.computer().focused_app().await
    } else {
        None
    };
    let app_key = app.as_deref().unwrap_or("*");
    let out = {
        let g = gate.lock().unwrap_or_else(|e| e.into_inner());
        GateRunner::process(records, &g, app_key)
    };
    let mut rows = Vec::new();
    exec_rows(&out.executed, &mut rows);
    // Gate-approved held actions execute now.
    if !out.approved_tail.actions.is_empty() {
        let recs = executor.run_approved(&out.approved_tail).await;
        for rec in &recs {
            if let ExecRecord::Executed {
                index, ok, error, ..
            } = rec
            {
                rows.push(match error {
                    Some(e) => format!("#{index}: error {e}"),
                    None if !ok => format!("#{index}: failed"),
                    None => format!("#{index}: ok"),
                });
            }
        }
    }
    // Review items resolve per review mode (one level — a resubmitted
    // tail that hits another consequential item denies it).
    if let Some(req) = out.review.first() {
        let approved = match (review, approve) {
            (ReviewMode::Elicit, Some(f)) => f(req).await,
            // Fail closed — deny mode, or elicit without a live peer
            // (hermetic tests, disconnected client).
            _ => false,
        };
        if approved {
            {
                // Identity mints a session grant; unknown identity
                // approves this one action only — no `*` grant is ever
                // recorded (`focused-app-degrade` ADR).
                if let Some(app) = &app {
                    let mut g = gate.lock().unwrap_or_else(|e| e.into_inner());
                    g.approve(&req.action, app);
                }
            }
            let one = ActionBatch {
                schema_version: SCHEMA_VERSION,
                actions: vec![req.action.clone()],
            };
            let recs = executor.run_approved(&one).await;
            exec_rows(&recs, &mut rows);
            if !out.pending_tail.is_empty() {
                let tail = ActionBatch {
                    schema_version: SCHEMA_VERSION,
                    actions: out.pending_tail.clone(),
                };
                let recs = executor.run_batch(&tail).await;
                // Fresh decision point — re-query focus.
                let app2 = if recs
                    .iter()
                    .any(|r| matches!(r, ExecRecord::NeedsReview { .. }))
                {
                    executor.computer().focused_app().await
                } else {
                    None
                };
                let sub = {
                    let g = gate.lock().unwrap_or_else(|e| e.into_inner());
                    GateRunner::process(recs, &g, app2.as_deref().unwrap_or("*"))
                };
                exec_rows(&sub.executed, &mut rows);
                for r in &sub.review {
                    rows.push(format!(
                        "#{}: consequential action denied by policy (nested review not supported over MCP)",
                        r.index
                    ));
                }
            }
        } else {
            {
                let mut g = gate.lock().unwrap_or_else(|e| e.into_inner());
                g.deny();
            }
            rows.push(format!(
                "#{}: consequential action denied by policy (mcp_review={})",
                req.index,
                match review {
                    ReviewMode::Deny => "deny",
                    ReviewMode::Elicit => "elicit",
                }
            ));
            for a in &out.pending_tail {
                rows.push(format!("dropped behind denied review: {a:?}"));
            }
        }
    }
    for a in &out.dropped {
        rows.push(format!("dropped (gate denied/halted): {a:?}"));
    }
    rows
}

/// Bounded text digest of an `AxTree` (per `acp-perception-model` — the
/// agent pulls it on demand; budget keeps the digest small).
fn ax_digest(
    node: &oxdive_core::computer::AxNode,
    depth: usize,
    out: &mut String,
    budget: &mut usize,
) {
    if *budget == 0 || depth > 12 {
        if *budget == 0 && !out.is_empty() && !out.ends_with("[tree truncated]\n") {
            out.push_str("\u{2026} [tree truncated]\n");
        }
        return;
    }
    let name = node.name.as_deref().unwrap_or("");
    let line = format!(
        "{}{}{}\n",
        "  ".repeat(depth),
        node.role,
        if name.is_empty() {
            String::new()
        } else {
            format!(" \"{name}\"")
        }
    );
    if line.len() > *budget {
        *budget = 0;
        out.push_str("… [tree truncated]\n");
        return;
    }
    *budget -= line.len();
    out.push_str(&line);
    for c in &node.children {
        ax_digest(c, depth + 1, out, budget);
    }
}

/// Overlay that honestly fails in delegated mode — the MCP server is a
/// separate process with no channel into the host session's GPUI overlay
/// (`delegated-overlay` ADR + spec §5).
#[derive(Debug, Clone, Copy)]
pub struct DelegatedOverlay;

#[async_trait::async_trait]
impl Overlay for DelegatedOverlay {
    async fn annotate(&self, _args: &oxdive_core::action::AnnotateArgs) -> oxdive_core::Result<()> {
        Err(oxdive_core::Error::Other(anyhow::anyhow!(
            "overlay unavailable in delegated mode"
        )))
    }

    async fn clear(&self) -> oxdive_core::Result<()> {
        Err(oxdive_core::Error::Other(anyhow::anyhow!(
            "overlay unavailable in delegated mode"
        )))
    }

    async fn emphasize(&self, _target: &oxdive_core::action::Target) -> oxdive_core::Result<()> {
        Err(oxdive_core::Error::Other(anyhow::anyhow!(
            "overlay unavailable in delegated mode"
        )))
    }
}

/// The MCP server — one per session (agent spawns it via mcpServers).
#[derive(Clone)]
pub struct OxdiveMcp {
    executor: Arc<Executor<crate::HostComputer, DelegatedOverlay>>,
    gate: Arc<std::sync::Mutex<SafetyGate>>,
    review: ReviewMode,
}

impl OxdiveMcp {
    pub fn new(review: ReviewMode) -> oxdive_core::Result<Self> {
        let computer = crate::HostComputer::detect();
        Ok(Self {
            executor: Arc::new(Executor::new(computer, DelegatedOverlay)),
            gate: Arc::new(std::sync::Mutex::new(SafetyGate::new())),
            review,
        })
    }
}

#[tool_router]
impl OxdiveMcp {
    /// Drive the desktop: click/type/scroll/key/screenshot/etc. Emits a
    /// canonical action batch; consequential actions require review
    /// (see server instructions).
    #[tool(
        name = "computer",
        description = "Execute a batch of canonical desktop actions (click, right_click, double_click, middle_click, move, drag, scroll, type, key, annotate, pointer_emphasis, clear_annotations, wait, done). Returns one result row per action."
    )]
    async fn computer(
        &self,
        Parameters(args): Parameters<ComputerArgs>,
        peer: Peer<RoleServer>,
    ) -> std::result::Result<CallToolResult, ErrorData> {
        let peer = peer;
        let approve: ApproveHook<'_> = match self.review {
            ReviewMode::Elicit => Some(&move |req: &ReviewRequest| -> BoxFuture<'static, bool> {
                let peer = peer.clone();
                let what = format!("{:?}", req.action);
                Box::pin(async move { elicit_approve(&peer, &what).await })
            }),
            ReviewMode::Deny => None,
        };
        let rows = run_computer_tool(&self.executor, &self.gate, self.review, approve, args).await;
        Ok(CallToolResult::success(vec![ContentBlock::text(
            rows.join("\n"),
        )]))
    }

    /// Look at the screen — PNG of the primary display.
    #[tool(
        name = "screenshot",
        description = "Capture the primary display and return a PNG image. Call this to see the screen before acting."
    )]
    async fn screenshot(&self) -> std::result::Result<CallToolResult, ErrorData> {
        let obs = self
            .executor
            .computer()
            .observe(ObserveHint {
                frame: true,
                ax: false,
            })
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        let Some(frame) = obs.frame else {
            return Ok(CallToolResult::error(vec![ContentBlock::text(
                "no frame captured — screen capture unavailable",
            )]));
        };
        let png = encode_png(&frame)
            .map_err(|e| ErrorData::internal_error(format!("png encode: {e}"), None))?;
        use base64::Engine;
        let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
        Ok(CallToolResult::success(vec![ContentBlock::image(
            b64,
            "image/png",
        )]))
    }

    /// Read the accessibility tree — roles/names/bounds, bounded digest.
    #[tool(
        name = "ax_tree",
        description = "Return a bounded text digest of the accessibility tree (roles, names) to locate controls without a screenshot."
    )]
    async fn ax_tree(&self) -> std::result::Result<CallToolResult, ErrorData> {
        let obs = self
            .executor
            .computer()
            .observe(ObserveHint {
                frame: false,
                ax: true,
            })
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        let Some(tree) = obs.ax else {
            return Ok(CallToolResult::error(vec![ContentBlock::text(
                "no AX tree — accessibility bus unavailable",
            )]));
        };
        let mut out = String::new();
        let mut budget = 12_000usize;
        ax_digest(&tree.root, 0, &mut out, &mut budget);
        Ok(CallToolResult::success(vec![ContentBlock::text(out)]))
    }
}

/// `elicitation/create` round-trip — 60s timeout, expiry/errors deny
/// (`acp-review-channel` ADR: elicit is opt-in and fails closed).
async fn elicit_approve(peer: &Peer<RoleServer>, what: &str) -> bool {
    let Ok(schema) = ElicitationSchema::builder()
        .required_bool_property("allow", |b| b.title("Allow this consequential action?"))
        .build()
    else {
        return false;
    };
    let res = peer
        .create_elicitation_with_timeout(
            ElicitRequestParams::FormElicitationParams {
                meta: None,
                message: format!("OxDive consequential action under review: {what}"),
                requested_schema: schema,
            },
            Some(std::time::Duration::from_secs(60)),
        )
        .await;
    match res {
        Ok(r) if r.action == ElicitationAction::Accept => r
            .content
            .as_ref()
            .and_then(|c| c.get("allow"))
            .and_then(|v| v.as_bool())
            .unwrap_or(true),
        _ => false,
    }
}

#[tool_handler]
impl ServerHandler for OxdiveMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("oxdive-mcp", env!("CARGO_PKG_VERSION")))
            .with_protocol_version(ProtocolVersion::V_2025_03_26)
            .with_instructions(
                "OxDive desktop tools. Call `screenshot` or `ax_tree` to see the \
                 screen, then `computer` to act. Consequential actions are \
                 reviewed — denied by default in delegated mode.",
            )
    }
}

/// PNG-encode a captured frame (RGBA8 → PNG bytes).
fn encode_png(frame: &oxdive_core::computer::Frame) -> oxdive_core::Result<Vec<u8>> {
    use image::{ImageEncoder, RgbaImage, codecs::png::PngEncoder};
    if let oxdive_core::computer::FrameFormat::Png = frame.format {
        return Ok(frame.data.to_vec());
    }
    let img =
        RgbaImage::from_raw(frame.width, frame.height, frame.data.to_vec()).ok_or_else(|| {
            oxdive_core::Error::Other(anyhow::anyhow!("frame dims mismatch data len"))
        })?;
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(
            &img,
            frame.width,
            frame.height,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| oxdive_core::Error::Other(e.into()))?;
    Ok(out)
}

/// `oxdive mcp-serve` entry — stdio transport, exit on EOF.
pub fn cmd_serve(args: &[String]) -> oxdive_core::Result<()> {
    let mut review = ReviewMode::Deny;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--review" => {
                review = match args.get(i + 1).map(String::as_str) {
                    Some("elicit") => ReviewMode::Elicit,
                    Some("deny") | None => ReviewMode::Deny,
                    Some(other) => {
                        return Err(oxdive_core::Error::Provider(format!(
                            "unknown --review mode {other} (deny|elicit)"
                        )));
                    }
                };
                i += 2;
            }
            "-h" | "--help" => {
                eprintln!("usage: oxdive mcp-serve [--review deny|elicit]");
                return Ok(());
            }
            _ => i += 1,
        }
    }
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| oxdive_core::Error::Other(e.into()))?;
    rt.block_on(async move {
        let server = OxdiveMcp::new(review)?;
        let service = server
            .serve(rmcp::transport::io::stdio())
            .await
            .map_err(|e| oxdive_core::Error::Other(anyhow::anyhow!("mcp serve: {e}")))?;
        service
            .waiting()
            .await
            .map_err(|e| oxdive_core::Error::Other(anyhow::anyhow!("mcp serve wait: {e}")))?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxdive_core::action::{KeyArgs, PointerArgs, Target};
    use oxdive_core::fake::{FakeComputer, FakeOverlay};

    fn args(actions: Vec<Action>) -> ComputerArgs {
        ComputerArgs {
            actions,
            schema_version: None,
        }
    }

    #[tokio::test]
    async fn computer_tool_executes_and_reports_rows() {
        let executor = Executor::new(FakeComputer::new(), FakeOverlay::new());
        let gate = std::sync::Mutex::new(SafetyGate::new());
        let rows = run_computer_tool(
            &executor,
            &gate,
            ReviewMode::Deny,
            None,
            args(vec![Action::Wait { ms: 1 }]),
        )
        .await;
        assert_eq!(rows, vec!["#0: ok".to_string()], "{rows:?}");
    }

    #[tokio::test]
    async fn deny_mode_blocks_consequential_actions() {
        let executor = Executor::new(FakeComputer::new(), FakeOverlay::new());
        let gate = std::sync::Mutex::new(SafetyGate::new());
        let rows = run_computer_tool(
            &executor,
            &gate,
            ReviewMode::Deny,
            None,
            args(vec![Action::LeftClick(PointerArgs {
                target: Target::Point {
                    display_id: 0,
                    x: 1,
                    y: 1,
                },
                consequential: true,
            })]),
        )
        .await;
        assert!(
            rows.iter()
                .any(|r| r.contains("denied by policy (mcp_review=deny)")),
            "{rows:?}"
        );
        assert!(
            executor.computer().journal().is_empty(),
            "consequential click must never dispatch"
        );
    }

    #[tokio::test]
    async fn untargeted_key_runs_but_consequential_is_reviewed() {
        let executor = Executor::new(FakeComputer::new(), FakeOverlay::new());
        let gate = std::sync::Mutex::new(SafetyGate::new());
        let rows = run_computer_tool(
            &executor,
            &gate,
            ReviewMode::Deny,
            None,
            args(vec![Action::Key(KeyArgs {
                key: "enter".into(),
                modifiers: vec![],
                consequential: true,
            })]),
        )
        .await;
        assert!(
            rows.iter().any(|r| r.contains("denied by policy")),
            "{rows:?}"
        );
    }

    #[tokio::test]
    async fn denied_gate_drops_later_consequential_batches() {
        // deny() sets the gate's denied flag — a second batch's
        // consequential action is dropped, not re-reviewed.
        let executor = Executor::new(FakeComputer::new(), FakeOverlay::new());
        let gate = std::sync::Mutex::new(SafetyGate::new());
        let click = || {
            Action::LeftClick(PointerArgs {
                target: Target::Point {
                    display_id: 0,
                    x: 1,
                    y: 1,
                },
                consequential: true,
            })
        };
        let _ = run_computer_tool(
            &executor,
            &gate,
            ReviewMode::Deny,
            None,
            args(vec![click()]),
        )
        .await;
        let rows = run_computer_tool(
            &executor,
            &gate,
            ReviewMode::Deny,
            None,
            args(vec![click()]),
        )
        .await;
        assert!(
            rows.iter().any(|r| r.contains("dropped")),
            "post-deny batch should drop, got {rows:?}"
        );
    }

    #[tokio::test]
    async fn elicit_approval_executes_and_reports_rows() {
        // Identity set → the approval mints a durable app-scoped grant
        // (WI-0023); a same-class action then skips review.
        let computer = FakeComputer::new();
        computer.set_focused_app(Some("test-app"));
        let executor = Executor::new(computer, FakeOverlay::new());
        let gate = std::sync::Mutex::new(SafetyGate::new());
        let approve = |_: &ReviewRequest| -> BoxFuture<'static, bool> { Box::pin(async { true }) };
        let rows = run_computer_tool(
            &executor,
            &gate,
            ReviewMode::Elicit,
            Some(&approve),
            args(vec![Action::LeftClick(PointerArgs {
                target: Target::Point {
                    display_id: 0,
                    x: 1,
                    y: 1,
                },
                consequential: true,
            })]),
        )
        .await;
        assert!(
            rows.iter().any(|r| r.contains(": ok")),
            "approved action should report a result row: {rows:?}"
        );
        assert!(
            !executor.computer().journal().is_empty(),
            "approved click should have dispatched"
        );
        // The grant was recorded — a same-class action now runs without review.
        let rows = run_computer_tool(
            &executor,
            &gate,
            ReviewMode::Elicit,
            None, // hook absent — grant must carry it
            args(vec![Action::LeftClick(PointerArgs {
                target: Target::Point {
                    display_id: 0,
                    x: 2,
                    y: 2,
                },
                consequential: true,
            })]),
        )
        .await;
        assert!(
            !rows.iter().any(|r| r.contains("denied")),
            "granted class should not re-review: {rows:?}"
        );
    }

    #[tokio::test]
    async fn delegated_overlay_reports_error_row() {
        let executor = Executor::new(FakeComputer::new(), DelegatedOverlay);
        let gate = std::sync::Mutex::new(SafetyGate::new());
        let rows = run_computer_tool(
            &executor,
            &gate,
            ReviewMode::Deny,
            None,
            args(vec![Action::Annotate(oxdive_core::action::AnnotateArgs {
                kind: oxdive_core::action::AnnotateKind::Pointer,
                target: Target::Point {
                    display_id: 0,
                    x: 1,
                    y: 1,
                },
                text: None,
                ttl_ms: None,
            })]),
        )
        .await;
        assert!(
            rows.iter()
                .any(|r| r.contains("overlay unavailable in delegated mode")),
            "{rows:?}"
        );
    }

    #[test]
    fn ax_digest_bounds_output() {
        let mut root = oxdive_core::computer::AxNode {
            role: "window".into(),
            name: Some("root".into()),
            bounds: None,
            value: None,
            children: vec![],
        };
        for i in 0..500 {
            root.children.push(oxdive_core::computer::AxNode {
                role: "button".into(),
                name: Some(format!("b{i}")),
                bounds: None,
                value: None,
                children: vec![],
            });
        }
        let mut out = String::new();
        let mut budget = 2_000usize;
        ax_digest(&root, 0, &mut out, &mut budget);
        assert!(out.len() <= 2_100, "digest over budget: {}", out.len());
        assert!(out.contains("[tree truncated]"), "{out}");
    }
}
