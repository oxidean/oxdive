# WI-0022 plan — element values via AtspiValue

## S1 — pure seams + walk integration (atspi.rs)
1. `fn value_likely(role: &str) -> bool` — match on the 9-role set.
2. `fn format_value(text: Option<String>, cur: Option<f64>,
   min: Option<f64>, max: Option<f64>) -> Option<String>` — per
   encoding ADR; trim float rendering (`trim_float(f64)` helper:
   `{:.*}` → strip trailing zeros).
3. In `walk`, after `role` resolves and before `children` walk:
   `let value = if value_likely(&role) { node_value(conn, proxy).await }
   else { None };`
   `node_value` = proxies().value() → bounded text/cur/min/max reads
   → `format_value`. All `.ok()?`-style degrade; never returns Err.
4. Wire `value` into the returned `AxNode` (replace `:158` comment).

## S2 — hermetic tests
- `value_likely` accepts the 9 roles, rejects e.g. `frame`, `unknown`.
- `format_value` all 4 branches + float trimming (42.0→"42",
  42.5→"42.5", "45%" passthrough, range form).
- Walk-level integration test stays gated (needs session bus) —
  assert degrade shape only.

## S3 — doc + gates
- `computer.rs:66` doc comment updated to declare encoding.
- `cargo test -p oxdive`, clippy `-D warnings`, fmt, deny.
- Live smoke `oxdive run` (WSLg degrade path).

## Dependency note
No cross-item deps; independent of WI-0021's focus query except
sharing the IPC_TIMEOUT/MAX_DEPTH discipline.
