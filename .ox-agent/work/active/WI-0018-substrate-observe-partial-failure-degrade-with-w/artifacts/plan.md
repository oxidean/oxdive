# WI-0018 plan — observe() partial-failure degrade

## S1 — core type + all impls (red→green)

- `Observation.warnings: Vec<String>` in core/computer.rs; fix every
  literal (fake.rs default `Vec::new()`, diff tests, e2e helpers).
- Shared helper in `computer/mod.rs`:
  `warn_err(channel: &str, e: &crate::Error) -> String` — one format,
  three impls.
- linux/mod.rs observe(): restructure — collect `warnings` locally;
  frame arm: `c.frame(..).await` → `Ok(f)` diff / `Err(e)` →
  warnings.push + `None`; ax arm: `.await` → `Ok(t)` / `Err(e)` →
  warnings.push + `None`. Err iff `hint.frame && !hint.ax && frame
  failed`.
- windows/mod.rs: identical restructure.
- macos/mod.rs: same + ungranted-capture arm → warning when
  `hint.ax`, Err when `hint.frame` alone.
- Red→green: AC1–AC3 unit tests per impl (linux testable here;
  windows/macos arms compile-check via xwin/CI).

## S2 — loop surfacing (red→green)

- `SessionLoop.last_warnings: Vec<String>` field.
- `observe_with_warnings(&mut self) -> Option<Observation>` helper —
  wraps `.observe().await`, on Ok diffs warnings vs last_warnings
  (new → `ui.warn`, cleared → `ui.chunk("{ch} recovered")`), returns
  obs; on Err → `ui.warn("observe failed: {e}")` + None (today's
  `.ok()` silence becomes at least loud).
- Swap both call sites to the helper.
- AC4: FakeComputer-queued warning obs → ScriptedUi journal asserts.

## S3 — provider serialization + e2e + gates

- `user_message` warnings text part (`[warnings]\n…`) — AC5 unit
  test on the function's output parts.
- e2e.rs: FakeComputer queue + scripted session asserting the
  journaled Prompt carried warnings — the closest thing to AC6's
  live check runnable in-repo (real WSLg check is human-observable
  post-ship).
- Gate sweep: fmt, clippy -D warnings, workspace tests, deny, doc,
  windows-core check, xwin bin check.
- Commit + push.

## Files

- core/computer.rs, core/fake.rs
- computer/mod.rs (warn helper)
- computer/{linux,windows,macos}/mod.rs
- session.rs, e2e.rs
- provider/compat/mod.rs (user_message)
- compat/tests.rs (AC5)
