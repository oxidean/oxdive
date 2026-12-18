//! Session memory — `context/decisions/session-memory.md`.
//!
//! A transcript journal, not resume: `MemorySink` tee-wraps the
//! session's `UiSink` so every rendered line also lands in
//! `<data-dir>/oxkite/sessions/<id>.jsonl` (platform dir per
//! [`sessions_dir`]). Recall via `oxkite sessions list|show`.

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use oxkite_core::provider::SessionStatus;
use oxkite_core::safety::ReviewRequest;

use crate::session::UiSink;

/// Newest N sessions retained (`gc_sessions` on open).
const KEEP_SESSIONS: usize = 50;

/// Session journals — `$XDG_DATA_HOME` wins on every platform (it's
/// also the test seam), then `%LOCALAPPDATA%` on Windows,
/// `~/.local/share` on macOS/other unix.
pub fn sessions_dir() -> PathBuf {
    if let Ok(x) = std::env::var("XDG_DATA_HOME")
        && !x.is_empty()
    {
        return Path::new(&x).join("oxkite/sessions");
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(x) = std::env::var("LOCALAPPDATA")
            && !x.is_empty()
        {
            return Path::new(&x).join("oxkite/sessions");
        }
        if let Ok(x) = std::env::var("USERPROFILE")
            && !x.is_empty()
        {
            return Path::new(&x).join("AppData/Local/oxkite/sessions");
        }
    }
    std::env::var("HOME")
        .ok()
        .filter(|h| !h.is_empty())
        .map(|h| Path::new(&h).join(".local/share/oxkite/sessions"))
        .unwrap_or_else(|| PathBuf::from(".oxkite-sessions"))
}

/// Timestamp+nanos id — sortable, collision-immune, zero deps.
fn session_id() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = now.as_secs();
    // Civil date math without chrono: days → y/m/d.
    let days = secs / 86_400;
    let tod = secs % 86_400;
    let (y, m, d) = civil_from_days(days as i64);
    format!(
        "{y:04}{m:02}{d:02}{:02}{:02}{:02}-{:09}",
        tod / 3600,
        (tod % 3600) / 60,
        tod % 60,
        now.subsec_nanos()
    )
}

/// Howard Hinnant's civil-from-days algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn epoch_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// A `UiSink` tee — every rendered op lands in the journal file AND
/// forwards to the inner sink. Open once per session.
pub struct MemorySink<U: UiSink> {
    inner: U,
    /// None when the journal couldn't be opened — the sink degrades to
    /// a transparent wrapper (session memory must never block a run).
    w: Option<BufWriter<File>>,
    /// Status(Done) then the Done event both flow through `status()` —
    /// write the footer once.
    footer_written: bool,
    pub id: String,
}

impl<U: UiSink> MemorySink<U> {
    /// Open `sessions/<id>.jsonl` + write the header. Any filesystem
    /// failure degrades to the bare inner sink + a warn line — memory
    /// is best-effort, not a gate.
    pub fn wrap(inner: U, task: &str, provider_id: &str, model: Option<&str>) -> Self {
        Self::wrap_at(inner, sessions_dir(), task, provider_id, model)
    }

    /// `wrap` against an explicit dir — the test seam (avoids env
    /// mutation, which races under parallel `cargo test`).
    pub fn wrap_at(
        mut inner: U,
        dir: PathBuf,
        task: &str,
        provider_id: &str,
        model: Option<&str>,
    ) -> Self {
        let id = session_id();
        let path = dir.join(format!("{id}.jsonl"));
        let file = (|| {
            fs::create_dir_all(&dir)?;
            // 0700 dir — transcripts may contain secrets.
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
            }
            let file = File::create(&path)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
            }
            gc_sessions(&dir, KEEP_SESSIONS);
            std::io::Result::Ok(file)
        })();
        match file {
            Ok(f) => {
                let mut s = Self {
                    inner,
                    w: Some(BufWriter::new(f)),
                    footer_written: false,
                    id,
                };
                s.line(
                    "header",
                    &serde_json::json!({
                        "id": s.id,
                        "task": task,
                        "provider_id": provider_id,
                        "model": model,
                        "started_at": epoch_now(),
                    })
                    .to_string(),
                );
                s
            }
            Err(e) => {
                inner.warn(&format!("session journal unavailable: {e}"));
                Self {
                    inner,
                    w: None,
                    footer_written: false,
                    id,
                }
            }
        }
    }

    /// Append one `{ts, kind, text}` line (kind = chunk|status|warn|ask).
    fn line(&mut self, kind: &str, text: &str) {
        if let Some(w) = &mut self.w {
            let entry = serde_json::json!({"ts": epoch_now(), "kind": kind, "text": text});
            let _ = writeln!(w, "{entry}");
            let _ = w.flush();
        }
    }

    /// Final footer — called on terminal status (deduped).
    fn footer(&mut self, status: &SessionStatus) {
        if self.footer_written {
            return;
        }
        self.footer_written = true;
        if let Some(w) = &mut self.w {
            let entry = serde_json::json!({
                "ts": epoch_now(), "kind": "footer",
                "ended_at": epoch_now(), "final_status": format!("{status:?}"),
            });
            let _ = writeln!(w, "{entry}");
            let _ = w.flush();
        }
    }
}

#[async_trait]
impl<U: UiSink> UiSink for MemorySink<U> {
    async fn review(&mut self, req: &ReviewRequest) -> bool {
        let verdict = self.inner.review(req).await;
        self.line(
            "ask",
            &format!("review #{}: {:?} → {}", req.index, req.action, verdict),
        );
        verdict
    }

    async fn ask(&mut self, question: &str) -> String {
        let a = self.inner.ask(question).await;
        self.line("ask", &format!("{question} → {a}"));
        a
    }

    fn chunk(&mut self, text: &str) {
        self.line("chunk", text);
        self.inner.chunk(text);
    }

    fn status(&mut self, status: SessionStatus) {
        self.line("status", &format!("{status:?}"));
        if matches!(status, SessionStatus::Done | SessionStatus::Failed) {
            self.footer(&status);
        }
        self.inner.status(status);
    }

    fn warn(&mut self, msg: &str) {
        self.line("warn", msg);
        self.inner.warn(msg);
    }
}

/// Delete all but the newest `keep` session files.
pub fn gc_sessions(dir: &Path, keep: usize) {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    while files.len() > keep {
        let _ = fs::remove_file(files.remove(0));
    }
}

/// One session's listing row (parsed from the header line).
#[derive(Debug)]
pub struct SessionMeta {
    pub id: String,
    pub task: String,
    pub provider_id: String,
    pub final_status: Option<String>,
}

pub fn list_sessions(dir: &Path) -> Vec<SessionMeta> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files.reverse(); // newest first
    files
        .into_iter()
        .take(20)
        .filter_map(|p| {
            let text = fs::read_to_string(&p).ok()?;
            let mut meta = SessionMeta {
                id: p.file_stem()?.to_string_lossy().into(),
                task: String::new(),
                provider_id: String::new(),
                final_status: None,
            };
            for line in text.lines() {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
                    match v.get("kind").and_then(|k| k.as_str()) {
                        Some("header") => {
                            meta.task = v
                                .get("text")
                                .and_then(|t| {
                                    serde_json::from_str::<serde_json::Value>(t.as_str()?).ok()
                                })
                                .and_then(|h| {
                                    h.get("task").and_then(|t| t.as_str()).map(str::to_owned)
                                })
                                .unwrap_or_default();
                            meta.provider_id = v
                                .get("text")
                                .and_then(|t| {
                                    serde_json::from_str::<serde_json::Value>(t.as_str()?).ok()
                                })
                                .and_then(|h| {
                                    h.get("provider_id")
                                        .and_then(|t| t.as_str())
                                        .map(str::to_owned)
                                })
                                .unwrap_or_default();
                        }
                        Some("footer") => {
                            meta.final_status = v
                                .get("text")
                                .and_then(|t| {
                                    serde_json::from_str::<serde_json::Value>(t.as_str()?).ok()
                                })
                                .and_then(|f| {
                                    f.get("final_status")
                                        .and_then(|t| t.as_str())
                                        .map(str::to_owned)
                                })
                                .or_else(|| {
                                    v.get("final_status")
                                        .and_then(|t| t.as_str())
                                        .map(str::to_owned)
                                });
                        }
                        _ => {}
                    }
                }
            }
            Some(meta)
        })
        .collect()
}

pub fn read_session(dir: &Path, id: &str) -> Option<String> {
    // ids are timestamp-nanos — reject traversal defensively.
    if id.contains('/') || id.contains("..") {
        return None;
    }
    fs::read_to_string(dir.join(format!("{id}.jsonl"))).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxkite_core::action::{Action, PointerArgs, Target};

    struct NullSink;
    #[async_trait]
    impl UiSink for NullSink {
        async fn review(&mut self, _req: &ReviewRequest) -> bool {
            true
        }
        async fn ask(&mut self, _q: &str) -> String {
            "a".into()
        }
        fn chunk(&mut self, _t: &str) {}
        fn status(&mut self, _s: SessionStatus) {}
        fn warn(&mut self, _m: &str) {}
    }

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("oxkite-mem-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn journal_writes_header_events_footer() {
        let base = tmpdir("hdr");
        let dir = base.join("sessions");

        {
            let mut s = MemorySink::wrap_at(NullSink, dir.clone(), "do it", "compat", Some("m"));
            s.chunk("hello");
            s.warn("careful");
            s.status(SessionStatus::Done);
        }
        let files: Vec<_> = fs::read_dir(&dir).unwrap().collect();
        assert_eq!(files.len(), 1);
        let text = fs::read_to_string(files[0].as_ref().unwrap().path()).unwrap();
        let header = text
            .lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .find(|v| v.get("kind").and_then(|k| k.as_str()) == Some("header"))
            .expect("header line");
        let inner: serde_json::Value =
            serde_json::from_str(header.get("text").and_then(|t| t.as_str()).unwrap()).unwrap();
        assert_eq!(inner.get("task").and_then(|t| t.as_str()), Some("do it"));
        assert_eq!(
            inner.get("provider_id").and_then(|t| t.as_str()),
            Some("compat")
        );
        assert!(text.contains("hello"));
        assert!(text.contains("careful"));
        assert!(text.contains("final_status"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = files[0]
                .as_ref()
                .unwrap()
                .metadata()
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn failed_status_writes_footer_once() {
        let base = tmpdir("fail");
        let dir = base.join("sessions");
        {
            let mut s = MemorySink::wrap_at(NullSink, dir.clone(), "t", "p", None);
            s.status(SessionStatus::Failed);
            // A second terminal status (Done-event echoing after a
            // provider-emitted Status(Done)) must not double-footer.
            s.status(SessionStatus::Failed);
        }
        let files: Vec<_> = fs::read_dir(&dir).unwrap().collect();
        let text = fs::read_to_string(files[0].as_ref().unwrap().path()).unwrap();
        assert_eq!(text.matches("final_status").count(), 1);
        assert!(text.contains("Failed"));
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn gc_keeps_newest_n() {
        let dir = tmpdir("gc");
        fs::create_dir_all(&dir).unwrap();
        for i in 0..60 {
            fs::write(dir.join(format!("s{i:03}.jsonl")), "x").unwrap();
        }
        gc_sessions(&dir, 50);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 50);
        assert!(!dir.join("s000.jsonl").exists());
        assert!(dir.join("s059.jsonl").exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn list_and_read_round_trip() {
        let dir = tmpdir("list");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("20260101120000-000000001.jsonl");
        fs::write(
            &file,
            concat!(
                "{\"ts\":1,\"kind\":\"header\",\"text\":\"{\\\"id\\\":\\\"20260101120000-000000001\\\",\\\"task\\\":\\\"fix tests\\\",\\\"provider_id\\\":\\\"compat\\\"}\"}\n",
                "{\"ts\":2,\"kind\":\"chunk\",\"text\":\"hi\"}\n",
                "{\"ts\":3,\"kind\":\"footer\",\"ended_at\":3,\"final_status\":\"Done\"}\n"
            ),
        )
        .unwrap();
        let metas = list_sessions(&dir);
        assert_eq!(metas.len(), 1);
        assert_eq!(metas[0].task, "fix tests");
        assert_eq!(metas[0].provider_id, "compat");
        assert_eq!(metas[0].final_status.as_deref(), Some("Done"));
        assert!(
            read_session(&dir, "20260101120000-000000001")
                .unwrap()
                .contains("hi")
        );
        assert!(read_session(&dir, "../etc/passwd").is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn review_and_ask_are_journaled() {
        let base = tmpdir("ask");
        let dir = base.join("sessions");
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let mut s = MemorySink::wrap_at(NullSink, dir.clone(), "t", "p", None);
            let req = ReviewRequest {
                index: 0,
                action: Action::LeftClick(PointerArgs {
                    target: Target::Point {
                        display_id: 0,
                        x: 1,
                        y: 1,
                    },
                    consequential: true,
                }),
            };
            assert!(s.review(&req).await);
            assert_eq!(s.ask("which?").await, "a");
        });
        let files: Vec<_> = fs::read_dir(&dir).unwrap().collect();
        let text = fs::read_to_string(files[0].as_ref().unwrap().path()).unwrap();
        assert!(text.contains("review #0"));
        assert!(text.contains("which?"));
        std::fs::remove_dir_all(&base).ok();
    }
}
