# WI-0018 ship readiness — substrate observe partial-failure degrade

## What ships

`Observation.warnings` contract + per-channel degrade in all three
`observe()` impls, warning surfacing/dedupe/recovery in `SessionLoop`,
and a `[warnings]` text part reaching the model through compat
`user_message` (both tool modes). Commit `a236ec2`.

## Release notes

- A failed observe channel (e.g. xcb capture error, ungranted Screen
  Recording) no longer silently drops the AX tree and displays for the
  turn — the surviving channels return and the failure is carried in
  `Observation.warnings`.
- The session surfaces each new degrade once (`[warn] ...`), suppresses
  repeats, and prints a `— recovered` line when it clears; a total
  observe failure warns instead of going silent.
- The model sees the degrade (`[warnings]` part) and can fall back to
  AX — demonstrated live: the model acknowledged "screen capture
  failed" and completed the task AX-only.

## Rollout evidence

- 218 tests green incl. 5 new degrade tests (linux x3, session, compat)
- fmt / clippy --all-targets / deny / doc / workspace check green
- AC6 live on WSLg+Ninfer qwen3.8-27b: xcb capture failure warned →
  mode BatchedTools → model acknowledged → Done
- macOS path code-verified (AC7); macOS leg runs in its native CI leg

## Rollback

`git revert a236ec2` — the warnings field is additive; prior consumers
ignore it. Reverting restores the previous error-propagation contract
(channels drop silently again) with no data/state migration.

## Outstanding gates

Ship approval (this request). AC7 macOS-granted runtime check remains
a harness item (WI-0028 macOS granted-runtime harness) — the code path
is reviewed and covered by construction in the native leg.
