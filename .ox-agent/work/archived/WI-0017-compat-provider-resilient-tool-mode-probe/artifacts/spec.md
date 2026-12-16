# WI-0017 spec — compat provider: resilient tool-mode probe

covers:
- crates/oxdive/src/provider/compat/mod.rs
- crates/oxdive/src/provider/compat/wire.rs
- crates/oxdive/src/provider/compat/tests.rs
- crates/oxdive/src/main.rs
- .github/workflows/ci.yml

## Intent

`probe()` currently degrades to `Mode::JsonPrompt` on ANY failure —
schema rejection of `tool_choice:"required"` (Ninfer 400, observed
live), transport/5xx transients (model loading), or a prose answer.
Both real degrades seen (Ninfer smoke, CI e2e-live) were endpoint
quirks, not absent tool support. The probe becomes a classified
retry ladder with an escape hatch.

## Contracts

### probe() ladder

`probe(http, cfg) -> ProbeOutcome { mode: Mode, reason: ProbeReason }`:

1. POST the unchanged probe request (`tool_choice: "required"`).
2. **4xx on that request** → retry the identical request with
   `tool_choice` omitted (wire must carry NO `tool_choice` key —
   serde `skip_serializing_if` on `Option`; existing field already
   has it — assert the absent key in a wiremock body check).
   Tool_calls in the reply classify `BatchedTools`/`PerActionTools`
   via the existing batched-parse + malformed-retry logic.
3. **Transport error or 5xx** → retry up to 2 more times at +2s/+5s
   (total added latency ≤ ~7s). Success classifies normally.
4. **200 + prose-only content through the ladder** → `JsonPrompt`
   with `ProbeReason::NoToolCalls`.
5. Terminal `JsonPrompt` reasons: `RejectedToolChoice` (step-2 reply
   also failed/no-tools after required was rejected),
   `Unreachable` (transport/5xx exhausted), `NoToolCalls` (prose),
   `Malformed` (args parse failed twice — today settles
   PerActionTools; unchanged: PerActionTools keeps its meaning, the
   reason field only populates on JsonPrompt).

`ProbeReason` is internal to the module; the only public surface is
the formatted `mode:` chunk.

### Mode announcement

`CompatSession::new` emits on degrade:
`mode: JsonPrompt (endpoint rejected tool_choice)` /
`mode: JsonPrompt (probe unreachable after retries)` /
`mode: JsonPrompt (model answered in prose)`. Success modes stay
bare: `mode: BatchedTools` / `mode: PerActionTools`.
While the transient ladder waits, emit `mode: probing…` once before
the first retry.

### tool_mode override

`SessionCfg.extra["tool_mode"]` ∈ `auto`(default) | `toolcalls` |
`jsonprompt`; invalid values warn + fall back to `auto`. Pinned
non-auto modes skip `probe()` entirely (zero probe requests on the
wire) and announce `mode: BatchedTools (pinned)` /
`mode: JsonPrompt (pinned)`. `toolcalls` pins `BatchedTools` — the
batched wire is what `computer_tool()` advertises; an endpoint that
can only do per-action args answers malformed on its first real
call and the existing corrective path handles it. Plumbed through
the bar's provider config the same way other extras flow (no new
flag surface; `--set tool_mode=...` already works via extras).

## Acceptance criteria

- AC1: wiremock sequence [400 on required] → [200 + tool_calls w/o
  tool_choice] → session announces `BatchedTools`; the second
  request's body carries NO `tool_choice` key (assert on captured
  request JSON).
- AC2: wiremock sequence [503, 503, 200 + tool_calls] → mode
  classifies (any tools mode); a `mode: probing…` chunk precedes
  the mode line.
- AC3: wiremock [503 ×4] → `mode: JsonPrompt (probe unreachable
  after retries)`; session still functions in JSON mode.
- AC4: wiremock [200 + prose content, no tool_calls] →
  `mode: JsonPrompt (model answered in prose)`.
- AC5: `extra["tool_mode"]="toolcalls"` → ZERO probe requests
  (request count == real turns only), `mode: BatchedTools (pinned)`.
- AC6: `extra["tool_mode"]="bogus"` → behaves as `auto` (probe runs),
  warns once.
- AC7: existing probe tests (batched/per-action/prose classification)
  still pass unchanged — ladder is additive over the same replies.

## Non-goals

- Mid-session mode switching (rejected — see brainstorm C).
- Retrying inside a running session (probe only runs at start()).
- Optimistic-first mode (rejected — burns a real turn).

## Rollback

Revert the WI commit; the ladder is additive — no on-disk state,
no wire schema change beyond omitting `tool_choice` on retry.
