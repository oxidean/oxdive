# Option analysis — poll cadence + event synthesis

Devin Cloud is poll-only; the loop must turn a message list into a
bounded `Event` stream.

## Poll cadence

### Option A — fixed interval, jittered (RECOMMENDED)

Base 2s, ±25% jitter, configurable via `extra["poll_ms"]` (tests inject
~10ms). Simple, predictable, polite enough for a single-user agent.
- ✅ Trivially testable; no state machine.
- ❌ No adaptivity — idle sessions poll as often as busy ones.

### Option B — exponential backoff on idle

1s → 8s cap while message list unchanged; reset to 1s on new content.
- ✅ Kinder to the API on long runs.
- ❌ More states to test; status latency varies visibly in the bar.

Recommendation: A for WI-9 (predictable > clever), note B as a future
knob. The poll task is a `tokio::select!` on interval vs a oneshot
shutdown (`cancel`/drop).

## Event synthesis

### Option A — diff by message count + status enum map (RECOMMENDED)

Track `seen_count`; each poll: `messages[seen..]` → one `Chunk` each;
map the session `status` field to `SessionStatus` (`working`→`Acting`,
`suspended`→`Paused`, terminal→`Done{summary}`/`Error`). Emit `Done`
once and stop polling.
- ✅ Simple, monotonic, no IDs needed if the list is append-only.
- ⚠️ If Devin rewrites/truncates history, a count-cursor could skip —
  mitigate by keying on last-seen message id when present.

### Option B — full replay each poll

Send every message every time; UI dedupes.
- ❌ Transcript spam; pushes dedupe work into the bar for no gain.

### Option C — structured_output_schema as the result channel

Devin supports a JSON schema on session create; the final structured
result could become the `Done{summary}`.
- ✅ Typed completion signal, richer than free text.
- ❌ Adds a second result channel to keep consistent with the text one.
- Recommendation: **defer** — ship text-only in WI-9, note the option in
  the ADR for a follow-up if richer reporting is wanted.

## Backpressure

`mpsc` bounded channel (SPI contract). Chunks are small and polls are
slow — a 256-cap channel with producer-side `try_send`→await fallback
never blocks meaningfully; on full, hold the diff and retry next tick
(cheap because the cursor only advances on successful sends).
