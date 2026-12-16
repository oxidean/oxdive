# Brainstorm — probe request wire shape

## Question

When `tool_choice: "required"` is rejected, what does the retry send?

## Options

**A. Omit `tool_choice` entirely (recommended)** — `tool_choice: None`
already serializes as absent on the wire (serde skip). Maximally
compatible: LiteLLM/vLLM/llama.cpp/ninfer all tolerate tools + no
choice. Risk addressed by the probe's prompt ("Reply ONLY by calling
the tool") making a prose answer itself the no-tools signal.

**B. `tool_choice: "auto"`** — explicit but still a `tool_choice`
field; an endpoint that can't parse the enum may reject `"auto"` too.
Rejected: same class of brittleness, no information gain over absent.

**C. `tool_choice: {"type":"function","function":{"name":"computer"}}`**
— force a specific tool. Rejected: yet another enum variant endpoints
can reject; `required` already covers "must call something".

## Wire hygiene check

Verify on the wire that `tool_choice: None` sends NO key (not
`"tool_choice": null`) — serde should skip, but wiremock's
`received_requests` gives a cheap real-bytes assert in tests.

## Recommendation

A — omit the field on the fallback attempt.
