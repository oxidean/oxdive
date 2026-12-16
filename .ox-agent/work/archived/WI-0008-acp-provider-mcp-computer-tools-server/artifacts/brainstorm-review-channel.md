# Option analysis — consequential review in the delegated (MCP) path

The MCP server's `SafetyGate` produces `NeedsReview`, but the server is a
subprocess of the ACP agent — no `UiSink` in process. How does the user
approve/deny?

## A. MCP elicitation

The server sends an `elicitation/create` request through the agent, which
surfaces it to the user in its own UI (ACP agents map elicitations to
their permission dialogs).

- Pros: zero extra plumbing; uses the protocol's designed channel; user
  sees the prompt in the agent's surface (consistent UX).
- Cons: elicitation support varies across agents; adds a round-trip per
  consequential action; the question reaches the user in the AGENT's UI,
  not our bar — two control surfaces.

## B. Auto-deny consequential

Gate config `mcp_auto_deny` — consequential actions fail closed with a
result telling the agent "consequential action denied by policy; describe
the step or ask the user to run oxdive directly".

- Pros: trivially safe; no protocol dependency.
- Cons: SkyDive-parity requires review, not refusal — delegated agents
  can't do anything meaningful under it. Only viable paired with a
  config knob for trusted agents.

## C. Bar backchannel socket — the parity answer

`oxdive mcp-serve` connects to a unix socket the bar shell exposes;
`UiSink::review` renders in our bar with approve/deny, decision returns
over the socket, MCP tool responds allowed/denied.

- Pros: one control surface (ours); full review-card UX; the gate's
  grant model (session-scoped per app) works unchanged.
- Cons: real plumbing — socket lifecycle, the bar must run, a second
  channel for auth/liveness.

## Recommendation

**A + B composed, C deferred:** default `auto-deny`; `--set
mcp_review=elicit` upgrades to elicitation where the agent supports it;
the socket backchannel is a WI-10/WI-15 follow-up when the bar is the
established home. This keeps WI-8 shippable without pretending the bar
channel exists.
