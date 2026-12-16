# Manual testing — first-run checklist

Per-OS hands-on pass for `main` before tagging `v0.1.0`. CI covers compile,
lint, unit, and scripted e2e; this list covers what CI can't: real displays,
real permissions, real models.

## Build / install

```sh
cargo build --release -p oxdive        # binary: target/release/oxdive
```

Or install from a release asset (after v0.1.0): tarball + `install.sh`,
`.deb`/`.rpm`/`.pkg.tar.zst` via your package manager, or either PKGBUILD
through `makepkg -si`.

## Preflight (all OSes)

```sh
OXDIVE_PROBE=1 oxdive   # prints detected substrate caps as JSON, exits
oxdive doctor           # per-cap rows + remediation hints; nonzero when a
                        # critical cap is missing
```

## Provider smoke (headless — easiest first signal)

Point at any OpenAI-compatible endpoint (Ollama, Ninfer, LiteLLM, vLLM):

```sh
oxdive run --base-url http://127.0.0.1:64090/v1 --model <model-id> \
  "describe the focused window, then done"
```

Expect: `mode: BatchedTools` (or `JsonPrompt` degrade with a reason line),
a `[review]` prompt before any consequential action, `[status] Done`.

Add `--vision` to attach screenshots; on a session without a readable
framebuffer the model sees a `[warnings]` degrade line instead of silence.

Actuation check:

```sh
oxdive run --base-url ... --model ... \
  'emit exactly this batch: [{"action":"move","x":200,"y":200},
   {"action":"done","summary":"moved"}]'
```

Approve at `[review]`; the pointer should physically land at (200,200).

Provider variants: `--provider acp:<name>` drives `devin acp` / `hermes acp` /
codex / claude (`OXDIVE_ACP_AGENT` overrides the binary); `--provider
devin-cloud --org <id> [--repo <full/name>]` delegates to Devin Cloud
(`DEVIN_API_KEY`).

## Bar (GUI)

```sh
oxdive                  # launches the floating bar, stays resident
```

- `Ctrl+Alt+Space` (macOS: `Cmd+Alt+Space`) — summon/hide the bar
- Submit a prompt — session view streams chunks; `[review]` cards gate
  consequential actions
- `Esc`×2 or the stop button — halt the session
- Annotations/emphasis should render as a click-through overlay during
  guide mode (`--guide` on `run`, or bar guide toggle if wired)

## macOS-specific

- `oxdive doctor --open` opens the System Settings panes for missing grants
  (Screen Recording, Accessibility, Input Monitoring)
- `bash packaging/macos/granted-check.sh` — end-to-end granted-runtime check
  on a real Mac session
- Unsigned builds: Gatekeeper warns — right-click → Open
- Chords use `Cmd`, not `Ctrl`

## Windows-specific

- No grants needed; unsigned exe trips SmartScreen → "More info → Run anyway"
- Per-Monitor-V2 DPI awareness is on — pointer targets are physical pixels

## Voice (optional)

`OXDIVE_VOICE=1 oxdive` — `Ctrl+Alt+V` (`Cmd+Alt+V` on macOS) toggles the mic;
transcribed speech lands in the prompt field as `🎙 ...` steered text.
`OXDIVE_VOICE_ENGINE=whisper` + `OXDIVE_VOICE_WHISPER_MODEL=<path>` for local
STT (default engine posts to `OXDIVE_BASE_URL`).

## Known gaps to expect (not bugs)

- Wayland: capture works via portal; global hotkeys are best-effort
- Bare `{"action":"done"}` is tolerated, but `done` without `summary` still
  costs a corrective turn on some models
- `screenshot`/`cursor_position` actuation actions return real data; on a
  headless/broken framebuffer they return `ok:false` honestly
- Voice hold-to-speak isn't wired (press-to-toggle only)
