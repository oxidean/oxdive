# WI-0029 spec — post-actuation result visibility before Done

## Contract
`SessionLoop::flush_terminal(&mut self, acc: TurnAcc)`:
1. If `!acc.parts.is_empty()` → `pending_results.push(acc.into_result())`.
2. Drain `pending_results` — `ui.chunk(r.summary)` each; if
   `r.data` non-empty also chunk `"{n} perception result(s) returned"`.
3. Then the existing summary chunk + `status(Done)`.

Call sites: `Event::Done` arm (:367, acc=default) and the in-batch
`done` site (:616, real acc). No provider prompt; no trait changes.

## ACs
1. ✅ Batch ending Done with actuations → user sees the per-action rows
   before the Done status — `terminal_batch_results_reach_user_before_done`
   (red pre-impl, green post).
2. ✅ `Event::Done` with pending_results non-empty → rows flushed —
   `event_done_flushes_pending_results`.
3. ✅ Empty batch + Done → unchanged output — `done_summary` and
   existing terminal tests unchanged, still green.
4. ✅ Perception `data` on terminal batch → count-note chunk —
   asserted in `event_done_flushes_pending_results`.
5. ✅ Gates: cargo test (workspace, 7 bins), clippy -D warnings, fmt,
   deny — all clean.

## Files
`crates/oxdive/src/session.rs` only.
