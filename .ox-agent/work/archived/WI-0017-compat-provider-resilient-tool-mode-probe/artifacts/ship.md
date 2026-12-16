# WI-0017 ship readiness — resilient tool-mode probe

## What shipped

- `probe()` → classified retry ladder (`compat/mod.rs`):
  `required` attempt → fallback minus `tool_choice` on 4xx →
  bounded backoff (0/2s/5s) on transport/5xx/unparseable →
  honest JsonPrompt with a reason.
- `ProbeReason` → reason-suffixed mode chunk
  (`mode: JsonPrompt (endpoint rejected tool_choice)` etc.);
  `mode: probing…` interim chunk during retry waits.
- `extra["tool_mode"]` override — `auto|toolcalls|jsonprompt`;
  pinned modes emit zero probe traffic.
- 6 wiremock tests pinning AC1–AC6 on real request bytes.
- Spec of record amended for the ladder contract.

## Evidence

- **Live**: real ninfer-serve (qwen3.8-27b, the smoke failure
  endpoint) → `mode: BatchedTools` → `[status] Done` — fixed on
  real wire bytes, run 2026-12-16T13:11Z.
- Gates: fmt, clippy `-D warnings`, 264 tests, deny, doc,
  windows-core check — all green.
- Commits: `fe8c1f5` impl, spec amend.

## Rollback

Revert `fe8c1f5` — additive change, no state, no wire break
(the only wire difference is omitting `tool_choice` on retry).

## Caveats

- 429 rate-limits classify as `RejectedToolChoice` rather than
  `Unreachable` — correct degrade, slightly wrong label (trivial).
- Malformed-args retry now sleeps 2s first (trivial).
- Real `tool_mode=toolcalls` pin against a per-action-only endpoint
  rides the existing corrective path — spec'd behavior.
