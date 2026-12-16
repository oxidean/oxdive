# Decision: executor dispatch semantics and session channel policy

Status: accepted 2026-12-15 (WI-0001 specification; refines
`provider-spi.md` and `action-protocol.md` where those deferred details).

## Decision

- **Stop-at-consequential:** `Executor::run_batch` routes overlay variants
  to `Overlay`, `AskUser`/`Done` to `ExecRecord::Control` (control-plane —
  never reach the substrate), all others to `Computer::act` — but a
  `consequential` action splits the batch: everything from that index
  onward returns `ExecRecord::NeedsReview` unexecuted. The WI-5 safety
  gate consumes `NeedsReview`; without it, batches halt at the first
  consequential action (fail-safe default, never silently skip).
  *(Amended post-verification-review: control-plane routing added — a
  `Done` sent to `computer.act` would double-report session end.)*
- **Order-preserving segmented flush:** contiguous substrate-bound
  actions accumulate into one `act` call, flushed before the next
  overlay/control op — temporal order matches batch order.
- **Positional outcome contract:** the i-th `Outcome` answers the i-th
  action submitted to that `act` call. `Outcome.index` is a substrate-side
  echo field, not the mapping key — a misbehaving backend cannot clobber
  another action's record. Missing outcomes produce fail-safe error
  records; extra outcomes are dropped.
  *(Added post-verification-review.)*
- **Session channels are bounded** — `Session::events()` returns a
  bounded `mpsc::Receiver<Event>`; producers coalesce `Chunk`s and may
  drop stale `Frame` payloads under pressure but NEVER drop
  `ActionBatch`/`Permission`/`Done`/`Error` events.
- **`test-support` feature** carries `FakeComputer` and any future test
  doubles; it is never in `default` features — the bin's `[dev-dependencies]`
  enables it, and release artifacts can't contain it.

## Rationale

- A batch that continues past a consequential action without review would
  defeat the gate — splitting is the only fail-safe semantic.
- Unbounded channels turn a runaway provider into OOM; bounded + coalesce
  keeps interactive feel (chunks are cosmetic, actions are sacred).
- Feature-gating the fake prevents accidental release coupling and keeps
  `cargo tree` audits (acceptance criterion) meaningful.

## Rejected alternatives

- Skip-and-flag consequential (execute around it) — unsafe, reorders user
  intent.
- `impl Stream` event API — not object-safe, complicates fakes.
- Fake in `#[cfg(test)]` only — unreachable from downstream crates' tests.

## Risks accepted

- `NeedsReview` with no gate yet means consequential actions stall until
  WI-5 — correct behavior for a foundation WI, flagged in spec scope-out.
