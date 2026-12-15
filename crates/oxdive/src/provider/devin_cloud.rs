//! Devin Cloud delegated-sessions provider — `context/decisions/
//! devin-cloud-delegated-sessions.md` and `delegated-poll-synthesis.md`.
//!
//! Devin Cloud drives its own machine: this adapter delegates the task
//! (`POST /v3/organizations/{org}/sessions`), polls messages + status,
//! and synthesizes `Event`s. It never emits `ActionBatch` — the
//! delegated nature rides the event stream, not the type system.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use oxdive_core::provider::{Event, Provider, Session, SessionCfg, SessionStatus};
use oxdive_core::{Error, Result};
use serde::Deserialize;
use tokio::sync::{Mutex, mpsc, oneshot};

const EVENTS_CAP: usize = 256;
const DEFAULT_API_BASE: &str = "https://api.devin.ai";
const DEFAULT_KEY_ENV: &str = "DEVIN_API_KEY";
const DEFAULT_ORG_ENV: &str = "DEVIN_ORG_ID";
const DEFAULT_POLL_MS: u64 = 2_000;

/// Resolved adapter configuration (spec contract 1).
#[derive(Debug, Clone)]
pub struct DevinCloudCfg {
    pub api_base: String,
    pub org: String,
    pub api_key_env: String,
    pub poll: Duration,
    pub repos: Vec<String>,
    pub max_acu_limit: Option<u32>,
    pub title: Option<String>,
}

impl DevinCloudCfg {
    pub fn resolve(cfg: &SessionCfg) -> Result<Self> {
        let x = &cfg.extra;
        let org = x
            .get("org")
            .and_then(|v| v.as_str())
            .map(str::to_owned)
            .or_else(|| std::env::var(DEFAULT_ORG_ENV).ok())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                Error::Provider("devin-cloud: missing org (use --org or DEVIN_ORG_ID)".into())
            })?;
        let api_key_env = x
            .get("api_key_env")
            .and_then(|v| v.as_str())
            .unwrap_or(DEFAULT_KEY_ENV)
            .to_owned();
        let poll_ms = x
            .get("poll_ms")
            .and_then(|v| v.as_u64())
            .unwrap_or(DEFAULT_POLL_MS);
        let repos = match x.get("repos") {
            Some(serde_json::Value::String(s)) => vec![s.clone()],
            Some(serde_json::Value::Array(a)) => a
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
            _ => Vec::new(),
        };
        let max_acu_limit = x
            .get("max_acu_limit")
            .and_then(|v| v.as_u64())
            .map(|n| n as u32);
        let title = x.get("title").and_then(|v| v.as_str()).map(str::to_owned);
        let api_base = x
            .get("api_base")
            .and_then(|v| v.as_str())
            .unwrap_or(DEFAULT_API_BASE)
            .trim_end_matches('/')
            .to_owned();
        Ok(Self {
            api_base,
            org,
            api_key_env,
            poll: Duration::from_millis(poll_ms.max(50)),
            repos,
            max_acu_limit,
            title,
        })
    }

    fn sessions_url(&self) -> String {
        format!("{}/v3/organizations/{}/sessions", self.api_base, self.org)
    }

    fn session_url(&self, id: &str) -> String {
        format!("{}/{}", self.sessions_url(), id)
    }
}

/// `provider_id: "devin-cloud"`.
pub struct DevinCloudProvider;

#[async_trait]
impl Provider for DevinCloudProvider {
    async fn start(&self, cfg: SessionCfg) -> Result<Box<dyn Session>> {
        let dc = DevinCloudCfg::resolve(&cfg)?;
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|e| Error::Provider(format!("devin-cloud client: {e}")))?;
        let (tx, rx) = mpsc::channel(EVENTS_CAP);
        Ok(Box::new(DevinCloudSession {
            cfg: dc,
            http,
            api_key: std::env::var(
                cfg.extra
                    .get("api_key_env")
                    .and_then(|v| v.as_str())
                    .unwrap_or(DEFAULT_KEY_ENV),
            )
            .ok(),
            state: Arc::new(Mutex::new(SessionState::default())),
            events_tx: tx,
            events_rx: Mutex::new(Some(rx)),
        }))
    }
}

#[derive(Default)]
struct SessionState {
    session_id: Option<String>,
    closed: bool,
    shutdown: Option<oneshot::Sender<()>>,
}

pub struct DevinCloudSession {
    cfg: DevinCloudCfg,
    http: reqwest::Client,
    api_key: Option<String>,
    state: Arc<Mutex<SessionState>>,
    events_tx: mpsc::Sender<Event>,
    events_rx: Mutex<Option<mpsc::Receiver<Event>>>,
}

#[async_trait]
impl Session for DevinCloudSession {
    async fn prompt(&self, prompt: oxdive_core::provider::Prompt) -> Result<()> {
        let mut st = self.state.lock().await;
        if st.closed {
            return Err(Error::Provider("devin-cloud: session closed".into()));
        }
        if st.session_id.is_some() {
            // Prompt-while-live degrades to steer (ADR contract).
            let id = st.session_id.clone().unwrap();
            let text = prompt.text;
            drop(st);
            return self.post_message(&id, &text).await;
        }
        let key = self.api_key.clone().ok_or_else(|| {
            Error::Provider(format!(
                "devin-cloud: missing API key (set {})",
                self.cfg.api_key_env
            ))
        })?;
        let mut body = serde_json::json!({ "prompt": prompt.text });
        if !self.cfg.repos.is_empty() {
            body["repos"] = serde_json::json!(self.cfg.repos);
        }
        if let Some(n) = self.cfg.max_acu_limit {
            body["max_acu_limit"] = serde_json::json!(n);
        }
        if let Some(t) = &self.cfg.title {
            body["title"] = serde_json::json!(t);
        }
        let resp = self
            .http
            .post(self.cfg.sessions_url())
            .bearer_auth(&key)
            .json(&body)
            .send()
            .await
            .map_err(|e| Error::Provider(format!("devin-cloud create: {e}")))?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(Error::Provider(format!(
                "devin-cloud create HTTP {status}: {text}"
            )));
        }
        let created: CreateResponse = serde_json::from_str(&text)
            .map_err(|e| Error::Provider(format!("devin-cloud create json: {e}")))?;
        st.session_id = Some(created.session_id.clone());
        let _ = self
            .events_tx
            .send(Event::Chunk(format!(
                "delegated to Devin Cloud session {} ({})",
                created.session_id, created.url
            )))
            .await;
        let _ = self
            .events_tx
            .send(Event::Status(SessionStatus::Thinking))
            .await;

        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        st.shutdown = Some(shutdown_tx);
        let id = created.session_id.clone();
        let cfg = self.cfg.clone();
        let http = self.http.clone();
        let tx = self.events_tx.clone();
        drop(st);
        tokio::spawn(poll_loop(cfg, http, id, key, tx, shutdown_rx));
        Ok(())
    }

    async fn steer(&self, text: String) -> Result<()> {
        let st = self.state.lock().await;
        match &st.session_id {
            Some(id) => {
                let id = id.clone();
                drop(st);
                self.post_message(&id, &text).await
            }
            None => {
                let _ = self
                    .events_tx
                    .send(Event::Error("devin-cloud: no session to steer".into()))
                    .await;
                Ok(())
            }
        }
    }

    async fn cancel(&self) -> Result<()> {
        let mut st = self.state.lock().await;
        if st.closed {
            return Ok(());
        }
        st.closed = true;
        if let Some(tx) = st.shutdown.take() {
            let _ = tx.send(());
        }
        let id = st.session_id.take();
        drop(st);
        if let (Some(id), Some(key)) = (id, self.api_key.clone()) {
            // Best-effort remote end — archive is the documented "close"
            // verb short of DELETE; a failed call never blocks teardown.
            let url = format!("{}/archive", self.cfg.session_url(&id));
            let _ = self.http.post(&url).bearer_auth(&key).send().await;
        }
        let _ = self
            .events_tx
            .send(Event::Status(SessionStatus::Done))
            .await;
        Ok(())
    }

    fn take_events(&mut self) -> Option<mpsc::Receiver<Event>> {
        self.events_rx.try_lock().ok()?.take()
    }
}

impl DevinCloudSession {
    async fn post_message(&self, id: &str, text: &str) -> Result<()> {
        let key = self.api_key.clone().ok_or_else(|| {
            Error::Provider(format!(
                "devin-cloud: missing API key (set {})",
                self.cfg.api_key_env
            ))
        })?;
        let resp = self
            .http
            .post(format!("{}/messages", self.cfg.session_url(id)))
            .bearer_auth(&key)
            .json(&serde_json::json!({ "message": text }))
            .send()
            .await
            .map_err(|e| Error::Provider(format!("devin-cloud message: {e}")))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(Error::Provider(format!(
                "devin-cloud message HTTP {status}: {body}"
            )));
        }
        Ok(())
    }
}

// ── wire shapes (docs.devin.ai/api-reference/v3) ──────────────────────

#[derive(Deserialize)]
struct CreateResponse {
    session_id: String,
    #[serde(default)]
    url: String,
}

#[derive(Deserialize)]
struct SessionInfo {
    status: String,
    #[serde(default)]
    status_detail: Option<String>,
}

#[derive(Deserialize)]
struct MessagesPage {
    #[serde(default)]
    items: Vec<MessageItem>,
}

#[derive(Deserialize)]
struct MessageItem {
    event_id: Option<String>,
    message: String,
    #[serde(default)]
    source: String,
}

// ── poll loop (delegated-poll-synthesis ADR) ──────────────────────────

/// Map the v3 status enum + status_detail to `SessionStatus`; `None`
/// means "no event worth emitting" (transient states).
fn map_status(status: &str, detail: Option<&str>) -> Option<SessionStatus> {
    match (status, detail) {
        ("new" | "claimed" | "resuming", _) => Some(SessionStatus::Starting),
        ("running", Some("waiting_for_user") | Some("waiting_for_approval")) => {
            Some(SessionStatus::Paused)
        }
        ("running", Some("finished")) => Some(SessionStatus::Done),
        ("running", _) => Some(SessionStatus::Acting),
        ("suspended", _) => Some(SessionStatus::Paused),
        ("exit", _) => Some(SessionStatus::Done),
        ("error", _) => Some(SessionStatus::Failed),
        _ => Some(SessionStatus::Thinking), // forward-compat unknown
    }
}

fn is_terminal(status: &str, detail: Option<&str>) -> bool {
    matches!(status, "exit" | "error") || (status == "running" && detail == Some("finished"))
}

/// Jitter: ±25% uniform around `base` (xorshift on nanos — non-crypto,
/// no dep needed).
fn jittered(base: Duration) -> Duration {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(0);
    let spread = base.as_millis() as u64 / 4;
    let jitter = (nanos % (2 * spread.max(1) + 1)) as i64 - spread as i64;
    let ms = (base.as_millis() as i64 + jitter).max(50) as u64;
    Duration::from_millis(ms)
}

async fn poll_loop(
    cfg: DevinCloudCfg,
    http: reqwest::Client,
    session_id: String,
    key: String,
    tx: mpsc::Sender<Event>,
    mut shutdown: oneshot::Receiver<()>,
) {
    let mut last_event_id: Option<String> = None;
    let mut first = true;
    loop {
        let sleep = tokio::time::sleep(jittered(cfg.poll));
        tokio::select! {
            _ = sleep => {}
            _ = &mut shutdown => return,
        }
        // Session status.
        match http
            .get(cfg.session_url(&session_id))
            .bearer_auth(&key)
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                match resp.json::<SessionInfo>().await {
                    Ok(info) => {
                        if let Some(s) = map_status(&info.status, info.status_detail.as_deref())
                            && tx.send(Event::Status(s)).await.is_err()
                        {
                            return;
                        }
                        if is_terminal(&info.status, info.status_detail.as_deref()) {
                            // Terminal → emit once and return (task exits).
                            let summary = format!("Devin session {session_id} {}", info.status);
                            let ev = if info.status == "error" {
                                Event::Error(format!("devin-cloud: session errored ({summary})"))
                            } else {
                                Event::Done { summary }
                            };
                            let _ = tx.send(ev).await;
                            return;
                        }
                    }
                    Err(e) => {
                        let _ = tx
                            .send(Event::Error(format!("devin-cloud poll json: {e}")))
                            .await;
                        return;
                    }
                }
            }
            Ok(resp) => {
                let _ = tx
                    .send(Event::Error(format!(
                        "devin-cloud poll HTTP {}",
                        resp.status()
                    )))
                    .await;
                return;
            }
            Err(e) => {
                let _ = tx
                    .send(Event::Error(format!("devin-cloud poll: {e}")))
                    .await;
                return;
            }
        }
        // Message diff — cursor on event_id (append-only, chronological).
        let url = format!("{}/messages", cfg.session_url(&session_id));
        let page: std::result::Result<MessagesPage, reqwest::Error> = (async {
            http.get(&url)
                .bearer_auth(&key)
                .send()
                .await?
                .json::<MessagesPage>()
                .await
        })
        .await;
        let page = match page {
            Ok(p) => p,
            Err(e) => {
                let _ = tx
                    .send(Event::Error(format!("devin-cloud messages: {e}")))
                    .await;
                return;
            }
        };
        let items = page.items;
        let start = match (first, &last_event_id) {
            (true, _) => 0,
            (false, Some(id)) => items
                .iter()
                .position(|m| m.event_id.as_deref() == Some(id.as_str()))
                .map(|i| i + 1)
                .unwrap_or(0),
            (false, None) => 0,
        };
        first = false;
        for m in &items[start..] {
            if m.source == "devin" && tx.send(Event::Chunk(m.message.clone())).await.is_err() {
                return;
            }
        }
        if let Some(id) = items.iter().rev().find_map(|m| m.event_id.clone()) {
            last_event_id = Some(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxdive_core::provider::Prompt;

    fn cfg(extra: serde_json::Value) -> SessionCfg {
        SessionCfg {
            provider_id: "devin-cloud".into(),
            model: None,
            base_url: None,
            extra: extra.as_object().cloned().unwrap_or_default(),
        }
    }

    #[test]
    fn cfg_requires_org() {
        assert!(DevinCloudCfg::resolve(&cfg(serde_json::json!({}))).is_err());
    }

    #[test]
    fn cfg_resolves_extra_and_env() {
        let c = DevinCloudCfg::resolve(&cfg(serde_json::json!({
            "org": "org-x", "repos": ["a", "b"], "max_acu_limit": 5,
            "poll_ms": 100, "title": "t"
        })))
        .unwrap();
        assert_eq!(c.org, "org-x");
        assert_eq!(c.repos, vec!["a", "b"]);
        assert_eq!(c.max_acu_limit, Some(5));
        assert_eq!(c.poll, Duration::from_millis(100));
        assert_eq!(c.api_key_env, "DEVIN_API_KEY");
        assert_eq!(c.api_base, DEFAULT_API_BASE);
    }

    #[test]
    fn cfg_repos_accepts_single_string() {
        let c = DevinCloudCfg::resolve(&cfg(serde_json::json!({
            "org": "o", "repos": "only"
        })))
        .unwrap();
        assert_eq!(c.repos, vec!["only"]);
    }

    #[test]
    fn status_map_covers_real_enum() {
        use SessionStatus as S;
        assert_eq!(map_status("new", None), Some(S::Starting));
        assert_eq!(map_status("claimed", None), Some(S::Starting));
        assert_eq!(map_status("resuming", None), Some(S::Starting));
        assert_eq!(map_status("running", Some("working")), Some(S::Acting));
        assert_eq!(map_status("running", None), Some(S::Acting));
        assert_eq!(
            map_status("running", Some("waiting_for_user")),
            Some(S::Paused)
        );
        assert_eq!(
            map_status("running", Some("waiting_for_approval")),
            Some(S::Paused)
        );
        assert_eq!(map_status("running", Some("finished")), Some(S::Done));
        assert_eq!(map_status("suspended", Some("inactivity")), Some(S::Paused));
        assert_eq!(map_status("exit", None), Some(S::Done));
        assert_eq!(map_status("error", None), Some(S::Failed));
        assert_eq!(map_status("future_status", None), Some(S::Thinking));
    }

    #[test]
    fn terminal_detection() {
        assert!(is_terminal("exit", None));
        assert!(is_terminal("error", None));
        assert!(is_terminal("running", Some("finished")));
        assert!(!is_terminal("running", Some("working")));
        assert!(!is_terminal("suspended", None));
    }

    #[test]
    fn jitter_stays_within_band() {
        for _ in 0..64 {
            let d = jittered(Duration::from_millis(2000));
            assert!(d >= Duration::from_millis(1500) && d <= Duration::from_millis(2500));
        }
    }

    // ── wiremock integration ─────────────────────────────────────────

    fn session_with(base: &str) -> DevinCloudSession {
        let sc = cfg(serde_json::json!({
            "org": "org-t", "api_base": base, "poll_ms": 40
        }));
        let dc = DevinCloudCfg::resolve(&sc).unwrap();
        let (tx, rx) = mpsc::channel(EVENTS_CAP);
        DevinCloudSession {
            cfg: dc,
            http: reqwest::Client::new(),
            api_key: Some("cog_test".into()),
            state: Arc::new(Mutex::new(SessionState::default())),
            events_tx: tx,
            events_rx: Mutex::new(Some(rx)),
        }
    }

    #[tokio::test]
    async fn prompt_creates_and_polls() {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("POST"))
            .and(wiremock::matchers::path("/v3/organizations/org-t/sessions"))
            .and(wiremock::matchers::header(
                "authorization",
                "Bearer cog_test",
            ))
            .respond_with(
                wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "session_id": "devin-1",
                    "url": "https://app.devin.ai/sessions/devin-1",
                    "status": "running"
                })),
            )
            .expect(1)
            .mount(&server)
            .await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path(
                "/v3/organizations/org-t/sessions/devin-1",
            ))
            .respond_with(
                wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "session_id": "devin-1", "status": "running",
                    "status_detail": "working", "org_id": "org-t",
                    "acus_consumed": 0, "created_at": 0, "updated_at": 0,
                    "pull_requests": [], "tags": [], "url": "u"
                })),
            )
            .mount(&server)
            .await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path(
                "/v3/organizations/org-t/sessions/devin-1/messages",
            ))
            .respond_with(
                wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "items": [
                        {"event_id": "e1", "message": "on it", "source": "devin",
                         "created_at": 0, "origin": "", "user_id": "", "username": ""}
                    ],
                    "end_cursor": "c1", "has_next_page": false, "total": 1
                })),
            )
            .mount(&server)
            .await;

        let mut s = session_with(&server.uri());
        let mut rx = s.take_events().unwrap();
        s.prompt(Prompt {
            text: "do the thing".into(),
            observation: None,
            results: None,
        })
        .await
        .unwrap();

        let mut saw_chunk = false;
        let mut saw_acting = false;
        for _ in 0..20 {
            match tokio::time::timeout(Duration::from_secs(2), rx.recv()).await {
                Ok(Some(Event::Chunk(t))) if t.contains("on it") => saw_chunk = true,
                Ok(Some(Event::Status(SessionStatus::Acting))) => saw_acting = true,
                Ok(Some(_)) => {}
                _ => break,
            }
            if saw_chunk && saw_acting {
                break;
            }
        }
        assert!(saw_chunk && saw_acting);
        s.cancel().await.unwrap();
    }

    #[tokio::test]
    async fn terminal_status_emits_done_once() {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("POST"))
            .and(wiremock::matchers::path("/v3/organizations/org-t/sessions"))
            .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(
                serde_json::json!({"session_id": "devin-2", "url": "u", "status": "running"}),
            ))
            .mount(&server)
            .await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path(
                "/v3/organizations/org-t/sessions/devin-2",
            ))
            .respond_with(
                wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "session_id": "devin-2", "status": "exit",
                    "org_id": "org-t", "acus_consumed": 0, "created_at": 0,
                    "updated_at": 0, "pull_requests": [], "tags": [], "url": "u"
                })),
            )
            .mount(&server)
            .await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path(
                "/v3/organizations/org-t/sessions/devin-2/messages",
            ))
            .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(
                serde_json::json!({"items": [], "has_next_page": false, "total": 0}),
            ))
            .mount(&server)
            .await;

        let mut s = session_with(&server.uri());
        let mut rx = s.take_events().unwrap();
        s.prompt(Prompt {
            text: "t".into(),
            observation: None,
            results: None,
        })
        .await
        .unwrap();

        let mut dones = 0;
        for _ in 0..10 {
            match tokio::time::timeout(Duration::from_secs(2), rx.recv()).await {
                Ok(Some(Event::Done { .. })) => dones += 1,
                Ok(Some(_)) => {}
                _ => break,
            }
        }
        assert_eq!(dones, 1);
    }

    #[tokio::test]
    async fn steer_before_prompt_errors_not_panics() {
        let server = wiremock::MockServer::start().await;
        let mut s = session_with(&server.uri());
        let mut rx = s.take_events().unwrap();
        s.steer("hi".into()).await.unwrap();
        match rx.recv().await {
            Some(Event::Error(e)) => assert!(e.contains("no session")),
            other => panic!("expected Error, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn cancel_archives_and_stops_polling() {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("POST"))
            .and(wiremock::matchers::path("/v3/organizations/org-t/sessions"))
            .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(
                serde_json::json!({"session_id": "devin-3", "url": "u", "status": "running"}),
            ))
            .mount(&server)
            .await;
        wiremock::Mock::given(wiremock::matchers::method("POST"))
            .and(wiremock::matchers::path(
                "/v3/organizations/org-t/sessions/devin-3/archive",
            ))
            .respond_with(wiremock::ResponseTemplate::new(200))
            .expect(1)
            .mount(&server)
            .await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(
                serde_json::json!({"items": [], "has_next_page": false, "total": 0}),
            ))
            .mount(&server)
            .await;

        let mut s = session_with(&server.uri());
        let _rx = s.take_events().unwrap();
        s.prompt(Prompt {
            text: "t".into(),
            observation: None,
            results: None,
        })
        .await
        .unwrap();
        s.cancel().await.unwrap();
        server.verify().await;
    }

    /// Live smoke — skipped unless OXDIVE_TEST_DEVIN_CLOUD=1 with real
    /// DEVIN_API_KEY + DEVIN_ORG_ID. Creates, polls once, cancels.
    #[tokio::test]
    #[ignore]
    async fn live_devin_cloud_round_trip() {
        if std::env::var("OXDIVE_TEST_DEVIN_CLOUD").ok().as_deref() != Some("1") {
            return;
        }
        let mut s = {
            let sc = cfg(serde_json::json!({"poll_ms": 500}));
            let dc = DevinCloudCfg::resolve(&sc).unwrap();
            let (tx, rx) = mpsc::channel(EVENTS_CAP);
            DevinCloudSession {
                cfg: dc,
                http: reqwest::Client::new(),
                api_key: std::env::var(DEFAULT_KEY_ENV).ok(),
                state: Arc::new(Mutex::new(SessionState::default())),
                events_tx: tx,
                events_rx: Mutex::new(Some(rx)),
            }
        };
        let _rx = s.take_events().unwrap();
        s.prompt(Prompt {
            text: "Reply with exactly: oxdive live test ok".into(),
            observation: None,
            results: None,
        })
        .await
        .unwrap();
        tokio::time::sleep(Duration::from_secs(3)).await;
        s.cancel().await.unwrap();
    }
}
