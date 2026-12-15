# Decision: guide-mode actuation converts to annotation + not-executed result

Status: accepted 2026-12-15 (WI-0007 brainstorming).
Analysis: `work/active/WI-0007-*/artifacts/brainstorm-actuation-disposition.md`.

## Decision

In Guide mode, model-emitted actuation actions are handled by a **hybrid
disposition** inside `SessionLoop::on_batch`:

- An actuation action carrying a resolvable `Target` is **rewritten to
  `PointerEmphasis` at that target** (executed via the overlay leg —
  SkyDive's literal "point at the control" behavior) and its `Outcome`
  row reports `ok:false` with detail `"guide mode — shown on screen,
  not performed"`.
- An actuation action without a target (`Key`, `Type`) produces only the
  not-executed `Outcome` row — nothing is dispatched anywhere.
- Non-actuation actions pass through `Executor` unmodified, including
  `Annotate`/`ClearAnnotations`/`PointerEmphasis`/`AskUser`/`Done`.

The results channel stays truthful: the provider sees the actuation did
not execute and can restate the step in prose.

## Rationale

Pure-drop hides the target from the user; pure-convert lies to the provider
about what happened. The hybrid keeps screen feedback honest AND the
results channel honest.

## Rejected

- Drop-only (screen shows nothing at the target — weaker than SkyDive).
- Convert-only (silently rewrites intent; `Outcome{ok:true}` would lie).

## Risks

- `PointerEmphasis` is a pulse, not a persistent marker — `Annotate` with a
  pointer kind is used when the action carries a meaningful label, emphasis
  otherwise; spec fixes the exact mapping per variant.
