//! Wire-level smoke for `oxkite sessions list|show` — real subprocess
//! against a fixture journal under a temp `XDG_DATA_HOME` (the recall
//! path `memory.rs` documents; no display needed).

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output};

/// Temp `XDG_DATA_HOME` root — sessions land in `<root>/oxkite/sessions`.
struct TestHome(PathBuf);

impl TestHome {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "oxkite-sessions-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn sessions_dir(&self) -> PathBuf {
        self.0.join("oxkite/sessions")
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_oxkite"))
            .args(args)
            .env("XDG_DATA_HOME", &self.0)
            .output()
            .expect("spawn oxkite")
    }
}

impl Drop for TestHome {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const SID: &str = "20261217000000-000000001";

/// One journal file in the exact `{ts,kind,text}` JSONL shape
/// `MemorySink::line`/`footer` writes.
fn write_fixture(home: &TestHome) {
    let dir = home.sessions_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let mut f = std::fs::File::create(dir.join(format!("{SID}.jsonl"))).unwrap();
    let header = serde_json::json!({
        "id": SID, "task": "summarize this", "provider_id": "openai-compat",
        "model": "qwen3:1.7b", "started_at": 1,
    });
    let lines = [
        serde_json::json!({"ts": 1, "kind": "header", "text": header.to_string()}),
        serde_json::json!({"ts": 2, "kind": "chunk", "text": "working on it"}),
        serde_json::json!({"ts": 3, "kind": "status", "text": "Acting"}),
        serde_json::json!({"ts": 4, "kind": "warn", "text": "slow frame"}),
        serde_json::json!({"ts": 5, "kind": "ask", "text": "approve click?"}),
        serde_json::json!({"ts": 6, "kind": "status", "text": "Done"}),
        serde_json::json!({"ts": 7, "kind": "footer", "ended_at": 8, "final_status": "Done"}),
    ];
    for l in lines {
        writeln!(f, "{l}").unwrap();
    }
}

#[test]
fn sessions_list_shows_fixture_row() {
    let home = TestHome::new("list");
    write_fixture(&home);
    let out = home.run(&["sessions", "list"]);
    assert!(out.status.success(), "{:?}", out);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains(SID), "{stdout}");
    assert!(stdout.contains("openai-compat"), "{stdout}");
    assert!(stdout.contains("Done"), "{stdout}");
    assert!(stdout.contains("summarize this"), "{stdout}");
}

#[test]
fn sessions_show_replays_journal_kinds() {
    let home = TestHome::new("show");
    write_fixture(&home);
    let out = home.run(&["sessions", "show", SID]);
    assert!(out.status.success(), "{:?}", out);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("working on it"), "{stdout}");
    assert!(stdout.contains("[status] Done"), "{stdout}");
    assert!(
        stdout.contains("— task: summarize this (openai-compat)"),
        "{stdout}"
    );
    assert!(stdout.contains("— ended: Done"), "{stdout}");
}

#[test]
fn sessions_show_missing_exits_nonzero() {
    let home = TestHome::new("missing");
    write_fixture(&home);
    let out = home.run(&["sessions", "show", "19990101000000000000000"]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("not found"), "{stderr}");
}

#[test]
fn sessions_unknown_subcommand_exits_two() {
    let home = TestHome::new("bogus");
    let out = home.run(&["sessions", "bogus"]);
    assert_eq!(out.status.code(), Some(2));
}
