---
covers:
  - crates/oxkite/src/session.rs
  - crates/oxkite/src/session_input.rs
  - crates/oxkite/src/memory.rs
  - crates/oxkite/src/instructions.rs
  - crates/oxkite/src/main.rs
  - crates/oxkite/src/ui/bar/shell.rs
  - crates/oxkite/src/provider/compat/mod.rs
  - crates/oxkite/src/provider/devin_cloud.rs
---

# Spec — WI-0010: session memory + custom instructions + steering polish

Three sub-features (decisions: `mid-run-steering.md`,
`custom-instructions.md`, `session-memory.md`).

## Contract 1 — `SessionInput` + steer queue

```rust
// session.rs (or session_input.rs)
pub struct SessionInput {
    pub events: Option<mpsc::Receiver<InputEvent>>,
    pub texts:  Option<mpsc::Receiver<String>>,
}
```

- `run_session_with_sink(cfg, task, overlay, sink, input: SessionInput)`
  — replaces the `Option<Receiver<InputEvent>>` param.
- `SessionLoop::new(..., input)` stores both; `select!` gains:
  ```rust
  t = next_text(&mut self.texts) => {
      self.ui.chunk(&format!("> {t}"));
      self.session.steer(t).await (warn on Err)
  }
  ```
- Steer is always live: thinking / acting / held-under-review /
  paused-takeover. Never gated.
- Bounded mpsc(64); producer `try_send`; full → `ui.warn("steer queue
  full")` — never blocks the UI.
- **Bar**: `user_submit` while `session.is_some()` →
  `steer_tx.try_send(text)` (replaces the WI-0010 "lands in WI-0010"
  warn); `steer_tx`/`steer_rx` is a NEW `mpsc::Sender<String>` on
  `SessionHandle` — `proxy_tx` stays `InputEvent` (`stop_session`
  sends `Chord` through it).
- `next_text(None)` pends (same pattern as `next_input`).

## Contract 2 — custom instructions (`instructions.rs`)

```rust
pub fn resolve_instructions(cwd: &Path) -> String;
```

- Reads `~/.config/oxkite/instructions.md` then
  `<cwd>/.oxkite/instructions.md`; concatenates present files with
  `\n\n---\n\n`; trims; caps 16k chars + `… [truncated]` marker.
- Wired in `run_session_parts`/`shell_cfg` → `extra["instructions"]`
  when non-empty.
- **compat**: `mod.rs` appends `\n\n## User instructions\n{text}` to
  the system prompt (after mode addenda).
- **devin-cloud**: create body `prompt` becomes
  `[User instructions]\n{text}\n\n{task}` when present.

## Contract 3 — session memory (`memory.rs`)

```rust
pub struct MemorySink<U: UiSink> { inner: U, w: Option<BufWriter<File>>, .. }
// wrap(inner, task, provider, model) — infallible; fs failure
// degrades to inner sink + warn (memory never blocks a run).
// wrap_at(inner, dir, ...) — test seam (no env mutation).
pub fn sessions_dir() -> PathBuf;        // ~/.local/share/oxkite/sessions
pub fn gc_sessions(dir: &Path, keep: usize); // newest-50
pub fn list_sessions(dir: &Path) -> Vec<SessionMeta>;
pub fn read_session(dir: &Path, id: &str) -> Option<String>;
```

- File `sessions/<id>.jsonl`: header line
  `{id, task, provider_id, model, started_at}`, then one
  `{ts, kind, text}` per sink op (`chunk`, `status`, `warn`, `ask`,
  `review` verdicts journaled under `ask`), footer
  `{ended_at, final_status}` on `Status(Done|Failed)`.
- `<id>` = `chrono`-free timestamp+nanos string (no new dep —
  `YYYYMMDDHHMMSS-nanos`); collision-immune via nanos.
- Wrap point: `run_session_parts` — `MemorySink` tees into the real
  sink (`ConsoleSink` or `BarUiSink`).
- Dir 0700 / files 0600. GC keeps newest 50 on session open.
- CLI: `oxkite sessions list` (last 20: id/provider/status/task) +
  `oxkite sessions show <id>` (transcript, kind-prefixed lines).

## Acceptance criteria

- [x] 1. Bar submit during a live session delivers `steer(text)` to the
   provider (journaled in `ScriptedSession` tests); FIFO order for
   multiple queued steers.
- [x] 2. Steer during gate review / takeover pause / acting — all reach the
   session (loop tests); queue full → warn, never panic/block.
- [x] 3. `run` + `shell` compile with `SessionInput`; substrate InputEvent
   path unchanged.
- [x] 4. `resolve_instructions` merges global+local with separator, trims,
   caps at 16k; missing files → empty → no `extra["instructions"]`.
- [x] 5. compat request body contains `## User instructions` when extra set
   (wiremock); devin-cloud create `prompt` prepends block.
- [x] 6. Every session writes `<id>.jsonl` (0700 dir / 0600 file); header +
   event lines + footer on Done/Failed; GC keeps ≤50.
- [x] 7. `oxkite sessions list` prints recent sessions; `show <id>` dumps the
   transcript; unknown id → clean error.
- [x] 8. Memory captures steers + asks + warns (tee sees UiOps).
- [x] 9. Full gate sweep green: `cargo test --workspace`, `clippy -D warnings`,
   `fmt --check`, `deny check`, `doc`, windows-core check.
- [x] 10. Loop tests cover: steer ordering, steer-during-held,
    closed-text-channel pend, memory-file footer on Failed.

## Non-goals

- Provider-history resume (`--resume <id>`).
- ACP/gui-model instruction injection.
- Transcript redaction/encryption (0600 perms documented).
- Console-path steering (bar owns steer UX; stdin = ask channel).
