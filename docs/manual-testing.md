# Manual testing — first-run checklist

Per-OS hands-on pass for `main` before tagging `v0.0.1`. CI covers compile,
lint, unit, and scripted e2e; this list covers what CI can't: real displays,
real permissions, real models.

## Build / install

```sh
cargo build --release -p oxkite        # binary: target/release/oxkite
```

Or install from a release asset (after v0.0.1): tarball + `install.sh`,
`.deb`/`.rpm`/`.pkg.tar.zst` via your package manager, or either PKGBUILD
through `makepkg -si`.

## Preflight (all OSes)

```sh
OXKITE_PROBE=1 oxkite   # prints detected substrate caps as JSON, exits
oxkite doctor           # per-cap rows + remediation hints; nonzero when a
                        # critical cap is missing
```

## Provider smoke (headless — easiest first signal)

Point at any OpenAI-compatible endpoint (Ollama, Ninfer, LiteLLM, vLLM):

```sh
oxkite run --base-url http://127.0.0.1:64090/v1 --model <model-id> \
  "describe the focused window, then done"
```

Expect: `mode: BatchedTools` (or `JsonPrompt` degrade with a reason line),
a `[review]` prompt before any consequential action, `[status] Done`.

Add `--vision` to attach screenshots; on a session without a readable
framebuffer the model sees a `[warnings]` degrade line instead of silence.

Actuation check:

```sh
oxkite run --base-url ... --model ... \
  'emit exactly this batch: [{"action":"move","x":200,"y":200},
   {"action":"done","summary":"moved"}]'
```

Approve at `[review]`; the pointer should physically land at (200,200).

Provider variants: `--provider acp:<name>` drives `devin acp` / `hermes acp` /
codex / claude (`OXKITE_ACP_AGENT` overrides the binary); `--provider
devin-cloud --org <id> [--repo <full/name>]` delegates to Devin Cloud
(`DEVIN_API_KEY`).

## Bar (GUI)

```sh
oxkite                  # launches the floating bar, stays resident
```

- `Ctrl+Alt+Space` (macOS: `Cmd+Alt+Space`) — summon/hide the bar
- Submit a prompt — session view streams chunks; `[review]` cards gate
  consequential actions
- `Esc`×2 or the stop button — halt the session
- Annotations/emphasis should render as a click-through overlay during
  guide mode (`--guide` on `run`, or bar guide toggle if wired)

## macOS-specific

- `oxkite doctor --open` opens the System Settings panes for missing grants
  (Screen Recording, Accessibility, Input Monitoring)
- `bash packaging/macos/granted-check.sh` — end-to-end granted-runtime check
  on a real Mac session
- Unsigned builds: Gatekeeper warns — right-click → Open
- Chords use `Cmd`, not `Ctrl`

## Windows-specific

- No grants needed; unsigned exe trips SmartScreen → "More info → Run anyway"
- Per-Monitor-V2 DPI awareness is on — pointer targets are physical pixels
- **Build on Windows, or feed the shaders.** `gpui_renderer_d3d11` compiles
  its HLSL with `fxc.exe`, which only exists on Windows. A `cargo xwin`
  cross-build from Linux/macOS silently embeds *empty* shader blobs in debug
  (and fails outright in release) — the binary runs but every window fails
  with `bar window failed to open: Creating DirectX renderer … was built
  without compiled shaders`. Either build natively (`cargo build --release`
  on Windows finds the SDK's `fxc.exe`), or point `GPUI_SHADERS_DIR` at the
  `.cso` files from a Windows build's `OUT_DIR` before cross-compiling.

## Voice (optional)

`OXKITE_VOICE=1 oxkite` — `Ctrl+Alt+V` (`Cmd+Alt+V` on macOS) toggles the mic;
transcribed speech lands in the prompt field as `🎙 ...` steered text.
`OXKITE_VOICE_ENGINE=whisper` + `OXKITE_VOICE_WHISPER_MODEL=<path>` for local
STT (default engine posts to `OXKITE_BASE_URL`).

## Known gaps to expect (not bugs)

- Wayland: capture works via portal; global hotkeys are best-effort
- Bare `{"action":"done"}` is tolerated, but `done` without `summary` still
  costs a corrective turn on some models
- `screenshot`/`cursor_position` actuation actions return real data; on a
  headless/broken framebuffer they return `ok:false` honestly
- Voice hold-to-speak isn't wired (press-to-toggle only)
