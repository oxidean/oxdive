# Decision: manual tool_mode override skips the probe

Status: accepted 2026-12-16 (WI-0017 brainstorming).

## Decision

`SessionCfg.extra["tool_mode"]` accepts `auto` (default — probe
ladder), `toolcalls` (assume ToolCalls, no probe), `jsonprompt`
(force JSON mode, no probe). Reachable via `--set tool_mode=...` and
the bar's provider-config surface; a pinned mode emits zero probe
requests on the wire.

## Why

The ladder fixes the diagnosed endpoints, but OpenAI-compatible is a
long tail — an escape hatch keeps a quirky-but-working endpoint usable
without a code change, and lets CI legs pin a known mode
deterministically when that's the point of the leg.

## Consequence

The override is per-session config, not persisted state; wrong pins
are user-visible via the `mode:` chunk and the provider error on the
first real turn.
