# Brainstorm — halt-during-review mechanism

## Options

### A. Loop-level select + stash (chosen)
`review_or_halt` helper: `tokio::select!{ biased; ie = self.next_input() => halt-or-stash, r = self.ui.review(req) => answer }`, looping until resolve. Non-halt events stash into `event_stash`; the main select arm reads stash-before-channel.
- + Uniform across sinks (console spawn-blocking AND bar oneshot);
  one seam, all callers.
- + `biased` input-first: a racing chord wins over a resolving review.
- − SessionLoop grows a stash field + helper; two call sites wrap.

### B. UiSink-level cancel token
Pass a `&AtomicBool`/watch into review; sinks poll it.
- − Threading a cancel token into UiSink changes the trait for every
  sink; console still needs spawn_blocking internally anyway; bar's
  oneshot path gains nothing — worse shape.

## Abandoned-read semantics (decided with A)
Console review abandoning mid-`read_line` leaks ONE spawn_blocking
thread holding `stdin().lock()` — bounded because halt ends the
session and no later stdin read runs. Bar abandon is clean. Both
documented; no mitigation needed.

## Stash ordering
Stash pops BEFORE the channel read — preserves arrival order vs
post-review events (an Activity mid-review still lands before a
later Activity — ordering only matters vs newer events, which stay
queued on the channel anyway).
