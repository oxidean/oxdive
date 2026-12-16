# Decision: `acp:<name>` provider_id + registry table + escape hatches

Status: accepted 2026-12-15 (WI-0008 brainstorming).
Analysis: `work/active/WI-0008-*/artifacts/brainstorm-registry.md`.

## Decision

`provider_id "acp:<name>"` resolves through a built-in table:

| name | command | args |
|---|---|---|
| devin | `devin` | `acp` |
| hermes | `hermes` | `acp` |
| codex | `codex-acp` | — |
| claude | `claude-agent-acp` | — |
| gemini | `gemini` | `--acp` |
| copilot | `copilot` | `--acp` |
| opencode | `opencode` | `acp` |

Escape hatches via `SessionCfg.extra`: `acp_command`, `acp_args`
(comma list), `acp_env.<K>=<V>` entries. Bare `acp` errors listing
known names.

Agent authentication stays the agent's own flow; spawn failure surfaces
the captured stderr tail (SDK-provided) so auth errors read clearly.

## Rationale

One adapter covers the registry; escapes cover everything else; matches
the `SessionCfg.extra` carrier convention (`vision`, `mode`).

## Rejected

- Per-agent provider_ids: N match arms for one adapter, still needs
  the escape hatch.

## Risks

- Table drifts as agents rename CLIs — cheap to update; escapes unblock.
