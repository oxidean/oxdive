# Decision: delegated-path review channel — auto-deny default, elicit opt-in

Status: accepted 2026-12-15 (WI-0008 brainstorming).
Analysis: `work/active/WI-0008-*/artifacts/brainstorm-review-channel.md`.

## Decision

The MCP server's `SafetyGate` resolves `NeedsReview` per `--set
mcp_review=<mode>`:

- **`deny` (default)** — consequential actions fail closed; the tool
  result tells the agent the action needs review and suggests it
  describe the step or have the user run `oxkite` directly.
- **`elicit`** — the server issues `elicitation/create` through the
  agent; approve/deny maps to allow/deny. Used where the agent
  advertises elicitation support.

The **bar-socket backchannel** (real `UiSink::review` cards for MCP
tool calls) is explicitly deferred — the bar is not yet the established
control surface; it rides a later WI.

## Rationale

Safe-by-default with a protocol-native upgrade path; no invented
plumbing before the bar channel exists.

## Rejected

- Elicitation as default: support varies; a silent-deny surprise is
  worse than an explicit mode.
- Backchannel now: doubles WI-8's surface (socket lifecycle, auth,
  liveness) for UX that lands better after WI-10.

## Risks

- Agents ignoring elicitation may hang the tool call — guarded by a
  bounded timeout → deny on expiry.
