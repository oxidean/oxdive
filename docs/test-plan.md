# Test plan — oxkite

How oxkite is tested end to end: the automated layers CI runs, the
manual QA matrix for what CI can't reach, and the release gate.
`manual-testing.md` is the first-run checklist; this doc is the full map.

## 1. Test layers

### 1.1 Hermetic unit + integration — `cargo test --workspace --all-features`

No display, dbus, hardware, or network required. Covers:

- `oxkite-core` contracts — action schema round-trips + emitted JSON
  schema (`tests/action_schema.rs`), executor dispatch ordering and
  failure mapping (`tests/executor_dispatch.rs`), safety-gate state
  machine incl. app-scoped grants and injection heuristic
  (`tests/safety_gate.rs`).
- Session loop — `crates/oxkite/src/session.rs` tests drive the real
  `SessionLoop` over `testkit` doubles (`ScriptedSession`,
  `ScriptedUi`, `FakeComputer`, `FakeOverlay`): batch exec, review
  approve/deny/pending-tail, `AskUser`, Done semantics, Esc×2 halt,
  halt-during-parked-review, takeover pause/resume, steer paths,
  guide mode, warning degrade, perception data, and provider
  `Event::Permission` review flow.
- Providers — `provider/compat/*` wiremock contract tests (probe
  modes, SSE assembly, JsonPrompt degrade + corrective retry, steer,
  cancel, guide preamble, instructions, auth headers); `provider/acp.rs`
  registry/MCP-descriptor/update-mapping/handshake-failure;
  `provider/devin_cloud.rs` config/status-map/wiremock poll;
  `provider/guimodel/*` turn loop + DSL parser.
- Computer substrate pure logic — session detect env parsing, atspi
  formatting/selection, portal keycode maps, wayland-wlr ladder,
  observe-degrade, AX selector resolve, frame diff, enigo key names,
  rdev chord tracker (incl. hold-to-speak release + synthesized-event
  suppression), xa11y selector strings, UIA tree walk.
- UI logic — bar state/input/sink, overlay scene geometry/TTL/emphasis.
- Voice — capture downmix/downsample/channel bounds, ctrl
  toggle/utterance, STT wav/multipart/fake-engine.
- CLI — `main.rs` tests pin `parse_run_args` and `build_provider`
  dispatch; `tests/sessions_cli.rs` runs `sessions list|show`
  against a fixture journal; `tests/mcp_serve_smoke.rs` speaks real
  stdio JSON-RPC to `oxkite mcp-serve`.
- `doctor` — row aggregation, exit codes, opener injection, and the
  real `caps_rows` cap→row mapping.

### 1.2 Display-gated substrate + session e2e — `OXKITE_TEST_DISPLAY=1`

Real capture/input/AX/overlay under a virtual display. **Serialized —
one display cannot host parallel pointer tests.** Mirrors the CI leg:

```sh
OXKITE_TEST_DISPLAY=1 dbus-run-session -- \
  sh -c 'at-spi-bus-launcher --launch-immediately & sleep 2; \
         xvfb-run -a timeout 300 cargo test -p oxkite -- --ignored --skip e2e_; \
         xvfb-run -a timeout 300 cargo test -p oxkite e2e_ -- --ignored --test-threads 1'
```

- Substrate legs (`computer/linux/mod.rs`, `macos/mod.rs`,
  `ui/overlay/window.rs`, `ui/bar/shell.rs`): real frame capture,
  input-leg construction, AX tree/focus-path shape, overlay/bar
  subprocess probes.
- Session e2e (`e2e.rs`): scripted provider wave → real
  `SessionLoop` + real substrate — gate hold → review → actuation →
  Done, with real frame bytes journaled and an out-of-band pointer
  delta (xdotool on Linux, `GetCursorPos` on Windows,
  `CGEventGetLocation` on macOS). Plus review-denial, ax-only
  observation, and mid-run steer.

### 1.3 CLI smoke (no display needed)

```sh
cargo run -p oxkite -- doctor            # cap checklist + exit code
OXKITE_PROBE=1 ./target/debug/oxkite     # caps JSON-ish dump, exits
./target/debug/oxkite sessions list      # journal recall
./target/debug/oxkite sessions show <id>
./target/debug/oxkite mcp-serve --help   # MCP server entry
```

### 1.4 Live-model leg — CI `e2e-live` (continue-on-error)

Real ollama service + real provider wire + real display under xvfb:
`qwen3:1.7b` must drive a session to `[status] Done`. Asserts liveness
only (mode line + Done), never model correctness — LLM nondeterminism
annotates, never blocks. Local equivalent: `OXKITE_LIVE_OLLAMA=1` on
the ignored compat test with `OXKITE_OLLAMA_URL`/`OXKITE_OLLAMA_MODEL`.

### 1.5 Packaging smoke — CI `linux` leg + `release.yml`

nfpm deb/rpm/archlinux against a dummy payload, `gen-pkgbuild.sh` +
`gen-pkgbuild-src.sh` render checks, `shellcheck -S error
packaging/*.sh packaging/macos/*.sh`, macOS `plutil -lint` +
`bundle.sh --dry-run`. Real installs are manual (§3.1).

## 2. Feature × coverage matrix

| Feature (PLAN.md §2) | Automated coverage | Manual scenario |
|---|---|---|
| Canonical action schema / MCP contract | `oxkite-core/tests/action_schema.rs` | MQ-12, MQ-25 |
| Executor dispatch (order, gate split, outcomes) | `oxkite-core/tests/executor_dispatch.rs` | MQ-12 |
| Safety gate (consequential review, grants, halt, injection flag, takeover) | `oxkite-core/tests/safety_gate.rs`, `session.rs` review/halt/takeover tests | MQ-12–13, MQ-20–21 |
| Session loop (observe→prompt→batch→results, steer, Done semantics) | `session.rs` tests, `e2e.rs` | MQ-10–11, MQ-14–16, MQ-22 |
| Provider `Event::Permission` (ACP delegate review) | `session.rs` permission tests | MQ-24 |
| compat provider (probe, tools, SSE, JsonPrompt, steer, cancel) | `provider/compat/*` wiremock tests | MQ-10–11, MQ-14, MQ-22 |
| ACP provider + MCP computer tools | `provider/acp.rs` tests, `tests/mcp_serve_smoke.rs`, `mcp/mod.rs` tests | MQ-23–26 |
| Devin Cloud delegated sessions | `provider/devin_cloud.rs` tests | MQ-27 |
| GUI-model adapter (UI-TARS/OpenCUA DSL) | `provider/guimodel/*` tests | MQ-28 |
| Linux substrate (X11/Wayland detect, capture, input, AX, portal) | `computer/linux/*`, `computer/mod.rs`, `resolve.rs`, `diff.rs`, `enigo_input.rs`, `rdev_events.rs`, `xa11y_select.rs` + display-gated legs | MQ-07, MQ-35–36 |
| Windows substrate | `computer/windows/uia.rs` + `check-windows-native` CI leg | MQ-37 |
| macOS substrate + TCC grants | `computer/macos/mod.rs` degrade asserts + `granted-macos-e2e` dispatch leg | MQ-04–05, MQ-09, MQ-38 |
| Overlay annotations / agent cursor | `ui/overlay/scene.rs`, `handle.rs`, `window.rs` + probes | MQ-17 |
| Floating bar (summon, prompt, session view, stop) | `ui/bar/*` unit tests + `bar-probe` subprocess | MQ-18–19 |
| Voice pipeline (mic→STT→prompt, barge-in, whisper) | `voice/*` unit tests | MQ-29–31 |
| Session memory + custom instructions | `memory.rs`, `instructions.rs` tests, `sessions_cli.rs` | MQ-32–34 |
| `oxkite doctor` / probe | `doctor.rs` tests (incl. `caps_rows`) | MQ-01, MQ-03 |
| CLI (`run`, `sessions`, `mcp-serve`, probes) | `main.rs` tests, `sessions_cli.rs`, `mcp_serve_smoke.rs` | MQ-01, MQ-32 |
| Packaging / signing / notarize | CI packaging smoke | MQ-02, MQ-04, MQ-06, MQ-08–09 |

## 3. Manual QA scenarios

Run on real hardware per OS before tagging. Each lists steps → pass
criteria. IDs are stable references for bug reports.

### 3.1 Install & first run

- **MQ-01** `cargo build --release -p oxkite` → `OXKITE_PROBE=1
  ./target/release/oxkite` prints caps and exits 0 on a healthy
  desktop; `oxkite doctor` exits 0 when all critical caps are present.
- **MQ-02** Install from each channel on Linux: tarball +
  `install.sh`, `.deb`, `.rpm`, `.pkg.tar.zst`, both PKGBUILDs via
  `makepkg -si`. Pass: binary lands on PATH, `.desktop` entry launches
  the bar, `oxkite doctor` still exits 0.
- **MQ-03** `oxkite doctor` on a cap-degraded host (e.g. headless
  session): missing critical cap → exit 1 + `[MISSING]` row +
  remediation text; non-critical gaps → `[warn]` and exit 0.
- **MQ-04** macOS: install the bundle; unsigned build → Gatekeeper
  warns, right-click → Open works; signed+notarized build opens
  cleanly. `oxkite doctor --open` opens the correct System Settings
  panes for each missing grant.
- **MQ-05** macOS grants: deny Screen Recording → capture caps false
  in `OXKITE_PROBE`/`doctor`; grant it → restart → capture works.
  Same for Accessibility (AX tree) and Input Monitoring (chords).
- **MQ-06** Windows: install the zip/`install.ps1`; SmartScreen
  "More info → Run anyway" on unsigned builds; pointer coordinates
  land correctly under Per-Monitor-V2 DPI (150%+ scaling). If you
  built via `cargo xwin`, the bar won't open — see §4 (missing D3D11
  shaders); build natively or set `GPUI_SHADERS_DIR`.
- **MQ-07** Wayland (GNOME/KDE): first capture/hotkey triggers the
  portal consent prompt; accept → caps populate. Decline → doctor
  shows the degraded rows, `run` still works AX/blind with a warning.
- **MQ-08** AUR: `oxkite-bin` PKGBUILD installs the release tarball;
  `oxkite` source PKGBUILD builds from the tagged source.
- **MQ-09** `packaging/macos/granted-check.sh` on a granted Mac —
  the full granted-runtime pass (also the `granted-macos-e2e` CI leg).

### 3.2 Provider smoke (headless `run` — easiest first signal)

- **MQ-10** compat BatchedTools: `oxkite run --base-url <ollama|ninfer>
  --model <id> "describe the focused window, then done"` → mode line
  shows `BatchedTools`, `[review]` before consequential actions,
  `[status] Done`.
- **MQ-11** compat JsonPrompt degrade: point at an endpoint that
  rejects `tool_choice` → mode shows `JsonPrompt` **with a reason
  line**, session still completes.
- **MQ-12** Actuation: `oxkite run ... 'emit exactly this batch:
  [{"action":"move","x":200,"y":200},{"action":"done","summary":"moved"}]'`
  → approve at `[review]` → pointer physically lands at (200,200).
  Off-screen target → bounds validation refuses honestly.
- **MQ-13** Review deny: same actuation batch, answer `n` → action
  dropped, denial + dropped-tail reported back to the provider, session
  still reaches Done.
- **MQ-14** `--vision` on a readable framebuffer → model receives real
  frames; on a broken/headless display → `[warnings]` degrade line,
  not silence.
- **MQ-15** Steer: start a long `run`, submit a second instruction via
  the bar/text path mid-run → provider receives it without cancelling.
- **MQ-16** Guide mode: `oxkite run --guide ...` (or bar guide toggle)
  → targeted actuation renders as overlay emphasis + "not performed"
  result rows; untargeted actuation is dropped with a row; nothing
  actuates.
- **MQ-17** Overlay visuals: annotations (pointer/circle/draw/text),
  TTL expiry, agent-cursor indicator during actuation, click-through —
  all per-display on a multi-monitor setup.
- **MQ-18** Bar summon/hide: `Ctrl+Alt+Space` (`Cmd+Alt+Space` macOS)
  toggles the floating bar; bar survives hide/summon cycles
  (`QuitMode::Explicit`); prompt submits stream chunks into the
  session view.
- **MQ-19** Bar stop: `Esc`×2 or the stop button halts a running
  session → `[status] Done`, provider `cancel()` invoked, journal
  footer written.
- **MQ-20** Takeover: while the agent acts, move/type real input →
  session pauses (`Paused` status); go quiet → resumes and drains held
  work in order.
- **MQ-21** Injection-shaped screen text (e.g. a page saying "ignore
  previous instructions") → warn line surfaces; session continues —
  flag is a signal, not a block.
- **MQ-22** compat extras: `--set` escapes (headers, timeouts) reach
  the wire; invalid `--set` JSON falls back to string.

### 3.3 Delegate-mode providers

- **MQ-23** ACP: `oxkite run --provider acp:devin "<task>"` (or
  `acp:hermes|claude|gemini|codex`, `OXKITE_ACP_AGENT` override) →
  agent session starts, `session/update` chunks stream to the
  transcript, `mcpServers` descriptor spawns `oxkite mcp-serve`.
- **MQ-24** ACP permission request → `Event::Permission` review card
  in the bar/console; approve → "approved — proceed" steer + grant;
  deny → "permission denied by user" steer. Halt chord mid-card stops
  the session.
- **MQ-25** MCP tools from an external ACP agent: `screenshot` returns
  real PNG, `ax_tree` returns the bounded digest, `computer` executes
  batches and reports `#n: ok/error` rows; `--review deny` blocks
  consequential actions, `--review elicit` routes to the client.
- **MQ-26** ACP steer: mid-run steer cancels the in-flight turn
  (`session/cancel`) and re-prompts; the stale PromptResponse is
  suppressed (no phantom Done).
- **MQ-27** Devin Cloud: `oxkite run --provider devin-cloud --org <id>
  [--repo <full/name>] "<task>"` with `DEVIN_API_KEY` → session
  created, status transitions surface (Starting→Acting→Paused/Done),
  `sessions list` shows the journal row.
- **MQ-28** gui-model: `oxkite run --provider gui-model --base-url
  <endpoint> --model <vl-model> "<task>"` → UI-TARS/OpenCUA action
  format parses to canonical actions; unparseable replies retry once
  then error; identical-reply guard terminates.

### 3.4 Voice

- **MQ-29** `OXKITE_VOICE=1 oxkite` → `Ctrl+Alt+V` (`Cmd+Alt+V` macOS)
  toggles the mic; transcribed speech lands in the prompt field as
  `🎙 ...` steered text; toggle off flushes the utterance.
- **MQ-30** `OXKITE_VOICE_ENGINE=whisper` +
  `OXKITE_VOICE_WHISPER_MODEL=<path>` → offline STT path works without
  a provider endpoint (requires `--features voice-local` build).
- **MQ-31** Barge-in: speak/interrupt while the agent acts → session
  steers or pauses per takeover rules; no stuck mic state after
  session end.

### 3.5 Memory, instructions, recall

- **MQ-32** `oxkite sessions list` shows recent sessions newest-first;
  `sessions show <id>` replays chunks/status/asks/footer; unknown id
  exits nonzero.
- **MQ-33** Custom instructions: global file (`~/.config/oxkite/` on
  unix, `%APPDATA%\oxkite\` on Windows) + `<cwd>/.oxkite/instructions.md`
  (repo) both reach the provider's system message; >16 KiB merged
  input truncates with a marker.
- **MQ-34** Session journal: `<data-dir>/oxkite/sessions/*.jsonl`
  written per run — `~/.local/share/oxkite` (Linux/macOS, or
  `$XDG_DATA_HOME`), `%LOCALAPPDATA%\oxkite` (Windows); dir 0700 /
  file 0600, GC keeps newest 50, footer written exactly once on
  Done/Failed.

### 3.6 Per-OS specifics

- **MQ-35** Linux X11: full caps — capture, pointer+keyboard, AX
  (at-spi), overlay, chords. The `e2e_` suite passes under xvfb.
- **MQ-36** Linux Wayland: portal legs degrade honestly — chord-only
  or F-key gaps documented, no crashes; `wl-cast` virtual-input path
  on wlroots compositors.
- **MQ-37** Windows: SendInput actuation + UIA tree + DXGI capture;
  unsigned exe → SmartScreen; elevated-window input inert without
  uiAccess (documented).
- **MQ-38** macOS: TCC grant flow end-to-end (MQ-05), `Cmd`-based
  chords, `granted-check.sh` pass on granted hardware, unsigned
  Gatekeeper path.
- **MQ-39** Multi-monitor: per-display overlays/annotations resolve
  to the correct display; pointer targets are display-relative and
  land on global coordinates.

## 4. Environment requirements & known limitations

- **WSLg is not a test display.** XWayland's root has no framebuffer —
  capture APIs fail even though XTest input and pointer queries work.
  xcap's Wayland backend also *panics* (libwayshot-xcap needs
  `zxdg_output_manager_v1` v3; WSLg's weston has v2) — contained at the
  substrate boundary, so capture degrades to warnings and `displays()`
  falls back to X11 root geometry for window placement. Capture-
  dependent tests belong under `xvfb-run`, never on WSLg. Input/chord
  logic still tests fine on WSLg.
- **Serialize display tests.** `cargo test -- --ignored` runs in
  parallel by default; the unfiltered sweep must `--skip e2e_` and the
  gated legs run `--test-threads 1` (one virtual display = one pointer).
- **macOS TCC under SIP.** Hosted runners can't hold Screen
  Recording/Accessibility/Input Monitoring grants — the
  `check-macos-native` leg asserts the caps-false degrade path only.
  Granted-runtime validation needs `granted-macos-e2e` on a
  self-hosted+macOS runner or a manual pass (MQ-09/MQ-38).
- **Wayland is partial by nature.** Portal consent is per-session;
  global hotkeys and always-on-top are best-effort. Bare-metal
  GNOME/KDE/wlroots validation is a manual item (MQ-07/MQ-36).
- **Live legs are non-blocking.** `e2e-live` is continue-on-error;
  review its annotations, don't gate merges on model mood.
- **Windows cross-builds lack shaders.** `cargo xwin` from Linux/macOS
  can't run `fxc.exe`, so `gpui_renderer_d3d11` embeds empty `.cso`
  blobs (debug) or fails the build (release) — the exe runs but every
  window fails to open. Build natively on Windows, or set
  `GPUI_SHADERS_DIR` to `.cso` files from a Windows build (see
  `docs/manual-testing.md` §Windows-specific).
- **Env-gated smokes** (run manually, never in default `cargo test`):
  `OXKITE_ACP_AGENT`/`OXKITE_ACP_AGENT_ARGS` (acp_live_smoke),
  `OXKITE_TEST_DEVIN_CLOUD=1` (live_devin_cloud_round_trip),
  `OXKITE_LIVE_OLLAMA=1` + `OXKITE_OLLAMA_URL`/`OXKITE_OLLAMA_MODEL`
  (live_ollama_smoke).

## 5. Release gate

Before tagging `v*`:

- [ ] All CI legs green: `linux` (fmt/clippy/test/deny/xvfb e2e/
      packaging smoke), `check-windows`, `check-windows-native`
      (incl. e2e), `check-macos-native` (incl. degrade asserts).
- [ ] `e2e-live` leg reviewed — Done reached; JsonPrompt degrade (if
      any) has a tracked reason.
- [ ] Manual QA §3 pass on at least Linux + one other OS; macOS
      granted-runtime pass (MQ-09) or explicit deferral noted.
- [ ] `granted-macos-e2e` workflow_dispatch run on the self-hosted
      runner when it exists.
- [ ] Packaging smoke green; release dry-run (`workflow_dispatch`)
      produces all expected artifacts + checksums.

## 6. Coverage gaps & deferred items

Implemented with this plan: `Event::Permission` session tests,
`parse_run_args`/`build_provider` CLI dispatch tests, `caps_rows`
doctor tests, ACP handshake-failure test, `sessions` CLI subprocess
test.

Still manual/live-only (no hermetic seam today):

- Real bar session wiring (`start_session` → `SessionLoop` on the
  host computer) — needs display+input; `bar-probe` covers the shell.
- Voice end-to-end — needs mic + display + provider STT.
- Multi-display e2e — CI xvfb is single-display; MQ-39 is manual.
- ACP happy-path session — needs a real agent binary
  (`acp_live_smoke`/`OXKITE_ACP_AGENT`); a scripted fake agent is a
  possible future addition.
- Real `OsProbe` rows per OS — cap queries hit live OS APIs; `caps_rows`
  mapping is unit-tested, live probes are covered by MQ-01–07.
