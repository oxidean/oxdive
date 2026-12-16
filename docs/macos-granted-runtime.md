# macOS granted-runtime validation

Hosted CI (`check-macos-native`) verifies the TCC-degrade contract:
compile, lint, unit tests, and the "no grants → optional legs absent,
doctor exits 1" path. Under SIP there is no non-GUI way to grant TCC
on a hosted runner, so **real** granted validation runs where the
three permissions actually exist — a dev Mac or a self-hosted runner.

## The three TCC panes

oXdive needs all of:

- **Screen Recording** — SCK frame capture (`MacCapture` leg)
- **Accessibility** — AX tree / resolve (`xa11y` leg)
- **Input Monitoring** — CGEventTap global-hotkey listener

Each is granted per-identity in System Settings → Privacy & Security.
`oxdive doctor` probes all three and exits 1 when a critical grant is
missing; `oxdive doctor --open` opens the panes directly.

## Identity — who actually gets the grant

TCC binds grants to the *responsible process*, not a file path:

- **cargo dev path** (`cargo run`, `cargo test`): grants attach to the
  launching **terminal** (Terminal.app / iTerm / etc.). Grant the three
  permissions to the terminal itself; prompts on first run may target
  the terminal, not `oxdive` — that is expected.
- **signed `.app`** (`packaging/macos/bundle.sh` + a real Developer ID
  cert): the app owns a stable identity and its own grants. This is the
  path shipped binaries use and the cleanest validation of what users
  will run.

`granted-check.sh` prefers `dist/Oxdive.app` when it exists and passes
`codesign --verify`, otherwise falls back to the cargo/terminal
identity; the report prints which identity was used.

## Running the harness

```sh
# cargo/terminal identity (fastest on a dev checkout)
bash packaging/macos/granted-check.sh

# explicit binary (e.g. a locally built .app payload)
bash packaging/macos/granted-check.sh --bin dist/Oxdive.app/Contents/MacOS/oxdive
```

Steps: (1) `oxdive doctor` preflight — fails fast with remediation when
grants are missing; (2) serialized e2e suite — scripted session loop
with real frames, physical pointer delta, denial path, AX-only
observation (`OXDIVE_TEST_DISPLAY=1 cargo test e2e_ -- --ignored
--test-threads 1`); (3) PASS/FAIL report with the identity used.

Expected tail on success:

```
preflight doctor:   rc=0
e2e suite:          rc=0
identity:           signed .app (stable TCC identity)
RESULT: PASS
```

## Self-hosted runner (CI)

`.github/workflows/ci.yml` carries `granted-macos-e2e`, gated on
`workflow_dispatch` — it never auto-runs on PR/push.

To bring it online:

1. Enroll a Mac as a GitHub self-hosted runner (repo or org level);
   ensure the `self-hosted` + `macOS` labels apply.
2. Log into the runner's **GUI session** and grant the three TCC
   permissions to whatever will launch builds (the runner's shell —
   typically the terminal app you run the agent from, or a wrapped
   launchd helper). TCC consent is GUI-only; it cannot be scripted.
3. Actions → CI → Run workflow — the job executes `granted-check.sh`
   on the runner.

Do **not** dispatch before a runner exists — the run will sit pending
harmlessly but pointlessly.

## Common failures

| Symptom | Cause | Fix |
|---|---|---|
| doctor exit 1, rows red | grant missing for the launching identity | `oxdive doctor --open`, grant, re-run |
| prompts target Terminal | cargo path binds grants to the terminal | grant the terminal app, or use signed .app |
| e2e "skipping — caps too thin" | grants present but process lacks them this session | re-check the identity; restart terminal after granting |
| prompts repeat every build | adhoc/unsigned binary — unstable TCC identity | use `bundle.sh` with a real cert |
