# Option analysis — custom instructions surface

User-authored standing instructions injected into provider context
(AGENTS.md pattern).

## File locations + precedence

### Option A — global + repo-local, concatenated (RECOMMENDED)

- `~/.config/oxdive/instructions.md` — global, user-wide.
- `./.oxdive/instructions.md` — repo-local (cwd at launch).
- Concatenate global then local (local later = wins on conflicts in
  natural-language terms; both survive).
- ✅ Matches AGENTS.md/CLAUDE.md conventions users already know.
- ✅ Zero-config; missing files = empty.

### Option B — global only

- ❌ Loses per-project steering — the most valuable half.

### Option C — config-file keys

`instructions = "..."` inside a TOML — premature (no config file yet;
the file *is* the format for prose).

## Injection scope

### Option A — compat + devin-cloud (RECOMMENDED)

- compat: `extra["instructions"]` → appended to the system prompt as
  a `## User instructions` section (after mode addenda).
- devin-cloud: prepended to the create `prompt` text as
  `[User instructions]\n…\n\n[task]` — Devin's own conventions honor
  repo AGENTS.md; ours rides along.
- ACP: defer — each ACP agent has its own instruction conventions
  (`devin acp` reads AGENTS.md already); injecting ours would double-prompt.
- GUI models: out of scope.

### Option B — all providers uniformly

- ❌ ACP agents own their context; double-injection is worse than none.

## Loading

`resolve_instructions(cwd) -> String` — reads both files, trims,
concatenates with a `\n\n---\n\n` separator, caps at ~16k chars with a
truncation marker. Wired in `run_session_parts`/`shell_cfg` →
`extra["instructions"]`.

## Recommendation

A+A. Precedence: global then local (local last = effective override).
