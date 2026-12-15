# Option analysis — agent registry + provider_id shape

## A. `acp:<name>` with built-in table — RECOMMENDED

`provider_id: "acp:devin"` → `{command:"devin", args:["acp"], env:{}}`.
Table ships devin, hermes, codex, claude, gemini, copilot, opencode.
`--set acp_command="..."` + `--set acp_args="a,b"` + `--set acp_env.K=V`
escape hatches cover agents the table doesn't know.

- Pros: one provider id family; config stays in SessionCfg.extra
  (established channel); `acp` bare errors with a known-agents list.
- Cons: table needs occasional updating (cheap, it's a match).

## B. Separate provider_ids per agent

`provider_id: "devin-acp"`, `"hermes-acp"`…

- Cons: N entries in the provider match for one adapter; custom commands
  still need the escape hatch — strictly worse.

## Auth handling

Not ours to solve — `devin auth login` / `hermes login` are the agents'
own flows; OxDive surfaces the agent's stderr tail on spawn failure
(SDK already captures it) so "not logged in" errors reach the user
readably.
