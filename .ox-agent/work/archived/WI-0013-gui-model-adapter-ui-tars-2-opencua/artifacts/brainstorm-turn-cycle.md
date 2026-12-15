# Cluster: turn cycle & error disposition

## Each turn: frame → model → one action → results → next frame
Loop pulls observation every turn anyway (vision=true) — the adapter
just consumes `Prompt.observation.frame`. Results arrive as
TurnResults with synthetic ids ("dsl-{n}") → injected as user text
("last action: ok/failed") since the dialect has no tool channel.

## Unparseable Action output
Options: (a) corrective user retry once ("output exactly one Action:
op(...)") then Event::Error — mirrors jsonprompt_corrective_retry;
(b) hard-fail immediately. Lean: (a) — GUI models drift format often;
one retry is cheap and already a proven pattern in tree.

## Step cap & loop guard
GUI agents loop-click forever on stale screens. Options: (a)
`gui_model.max_steps` extra (default 50) → Event::Done("step cap");
(b) repeat-detector: same action+coords 3× → warn/Done. Lean: both —
cap is the hard bound, repeat-guard catches the common failure early.

## Terminal semantics
finished(content)→Event::Done{summary}; empty action set after retry
→Error; transport non-200 →warn (reuse compat's transient posture).
