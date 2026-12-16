# Decision: custom instructions surface

Status: accepted 2026-12-15 (WI-0010 brainstorming).
Analysis: `work/active/WI-0010-*/artifacts/brainstorm-instructions.md`.

## Decision

User-authored standing instructions load from two files, concatenated:

1. `~/.config/oxdive/instructions.md` — global.
2. `./.oxdive/instructions.md` — repo-local (cwd at launch).

`resolve_instructions()` concatenates global-then-local (local last =
natural-language precedence), trims, caps at 16k chars with a
truncation marker, and lands the merged text in
`SessionCfg.extra["instructions"]`.

Injection is **provider-scoped**:

- **compat** — appended to the system prompt as `## User instructions`
  after mode addenda.
- **devin-cloud** — prepended to the create `prompt` as
  `[User instructions]\n…\n\n<task>`.
- **ACP** — deferred: agents own their instruction conventions
  (`devin acp` already reads AGENTS.md); double-injection is worse.
- **GUI models** — out of scope.

Missing/empty files → absent key → no prompt change.

## Rationale

- File-per-location mirrors AGENTS.md conventions; prose wants files,
  not config keys (no config file exists yet — this WI deliberately
  doesn't create one).
- Provider-scoped injection keeps each transport's context conventions
  authoritative.

## Rejected

- **Global-only** — loses per-project steering, the most valuable half.
- **Uniform all-provider injection** — double-prompts ACP agents.
- **TOML/config keys** — prose doesn't belong in config.

## Risks

- Instructions are prompt data — a hostile repo-local file could inject
  directives into the provider's context. This is identical to the
  AGENTS.md trust model (repo files influence agent behavior); the
  safety gate still reviews consequential actions regardless.
