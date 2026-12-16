# Decision: guide-mode enforcement is defense-in-depth

Status: accepted 2026-12-15 (WI-0007 brainstorming).
Analysis: `work/active/WI-0007-*/artifacts/brainstorm-enforcement-point.md`.

## Decision

Guide-mode actuation suppression is enforced at **two independent layers**:

1. **Provider prompt** — guide sessions inject a preamble instructing the
   model to emit only `annotate`/`pointer_emphasis`/`clear_annotations`/
   `ask_user`/`done` actions. Sets the register so well-behaved models stay
   annotate-only and few turns are wasted on dropped actuation.
2. **Loop filter** — `SessionLoop` carries `SessionMode`; `on_batch`
   partitions each `ActionBatch` into actuation vs non-actuation *before*
   executor dispatch. Actuation actions never reach `Executor` regardless
   of model output.

## Rationale

The safety gate's whole premise is that actuation restraint can't rest on
model compliance — the same applies to mode restraint. The prompt layer
fails soft (dropped actuation, still safe); the filter layer alone contains
a hostile or confused model. Two layers fail independently.

## Rejected

- Prompt-only: no guarantee; safety claim resting on model politeness.
- Filter-only: works, but wastes turns while the model retries actuation
  the prompt would have prevented.

## Risks

- Prompt text is a second place mode must be threaded — kept adjacent to
  the existing system-preamble construction in `compat/history.rs`.
