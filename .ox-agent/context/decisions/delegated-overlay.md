# Decision: delegated mode runs NullOverlay

Status: accepted 2026-12-15 (WI-0008 specifying).
Context: WI-0008 spec contract 5.

## Decision

`oxdive mcp-serve` executes tools with `NullOverlay`: the server runs as
a subprocess of the ACP agent — a separate process that can't share the
session's GPUI overlay channel. `Annotate`/`PointerEmphasis`/
`ClearAnnotations` actions return `ok:false` with
`"overlay unavailable in delegated mode"` rather than silently no-op.

## Rationale

Honest failure over fake success — the agent (and user reading results)
learns annotations aren't rendered in this mode and can rely on
`screenshot`/`ax_tree` + text description instead.

## Rejected

- Shared overlay via IPC into the host session: same plumbing problem as
  the deferred bar-socket backchannel — lands when that channel exists.
- Silently succeeding: lies to the agent about screen state.

## Risks

- Guide-parity: a delegated agent can't draw pointers — real limitation,
  recorded in the tool's error text.
