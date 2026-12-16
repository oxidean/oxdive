# Tech stack — crate index

Language: **Rust** on latest stable (`rust-toolchain.toml` pins `stable`; GPUI tracks it).
UI: **GPUI** (`zed-industries/gpui`, Apache-2.0, pre-1.0 — pin versions, upgrade deliberately).
Decision record: `context/decisions/language-and-ui.md`. Verified against crates.io 2026-12-15.

## UI
| Crate | Version | Role |
|---|---|---|
| `gpui` | 0.3 | GPU-accelerated UI — bar window, transcript, permissions, annotation overlay |
| `gpui_platform` | 0.3 | Native backend; features `font-kit` (macOS), `wayland` + `x11` (Linux); Windows needs none |

GPUI draws on Metal / D3D11 / wgpu at 120fps; borderless + always-on-top windows are first-class (Zed precedent). Its optional `screen-capture` feature wraps scap/windows-capture — evaluate before duplicating that path with xcap.

## Desktop substrate (per-OS, behind the `Computer` trait)
| Crate | Role |
|---|---|
| `xcap` 0.10 | Screen/window capture + recording: macOS ScreenCaptureKit, Windows WGC/DXGI, Linux X11 XCB + Wayland PipeWire |
| `enigo` 0.6 | Input synthesis: CGEvent / SendInput / XTest / Wayland virtual-pointer+keyboard |
| `rdev` 0.5 | Global input listener — Esc×2 cancel, summon hotkey, push-to-talk |
| `xa11y` 0.16 | Unified AX client across macOS AX / Windows UIA+IA2 / Linux AT-SPI — Playwright-style locators, purpose-built for computer-use agents |
| `atspi` 0.30 | Pure-Rust zbus AT-SPI2 (Linux) — xa11y's backend; also direct use for AX events |
| `uiautomation` 0.26 | Windows UIA control patterns — direct use where xa11y has gaps |
| `wl-cast` 0.2 | wlroots capture+input (ext-image-copy-capture / wlr-screencopy / virtual-input); portal fallback for GNOME/KDE |
| `ashpd` 0.13 | xdg-desktop-portal client (RemoteDesktop/ScreenCast on GNOME/KDE Wayland) |

Prior art to crib: `lindoelio/computer-use` (Rust; tiered ax/event/activate model on all 3 OSes), `microsoft/Hybrid-Computer-Use` (Go; dual-channel AX+GUI reference).

## Providers / agent protocols
| Crate | Role |
|---|---|
| `agent-client-protocol` 5 | Official ACP SDK — Client role spawning `devin acp` / `hermes acp` / codex / claude / gemini (features: `process`, `stdio`); MCP-over-ACP via `unstable_mcp_over_acp` |
| `agent-client-protocol-rmcp` 5 | rmcp↔ACP bridge — exposes our computer tools to spawned agents |
| `rmcp` 3 | Official Rust MCP SDK — OxDive's computer-tools server |
| `reqwest` + `serde` + `serde_json` | OpenAI-compatible tool loop (Ollama, Ninfer, LiteLLM, vLLM, OpenAI) + Devin Cloud REST |
| `portable-pty` 0.9 | Agent subprocesses |
| `tokio` 1 | Async runtime |

## Audio / streaming
| Crate | Role |
|---|---|
| `cpal` 0.18 | Mic capture (all 3 OSes) |
| `rubato` | Resampling |
| `nnnoiseless` or `webrtc-audio-processing` | VAD / echo cancellation |
| `whisper-rs` or `candle` | Local STT path (provider audio APIs for the cloud path) |
| `webrtc` / `gstreamer` / `ffmpeg-next` | Video/audio transport + encode where a provider takes streams |

## Workspace / infra
| Tool | Role |
|---|---|
| `anyhow` / `thiserror`, `tracing` + `tracing-subscriber` | Errors, logging |
| `cargo-dist` | Release installers/archives (Rust-native release tool) |
| `nfpm` | deb/rpm/apk/**archlinux** packages; PKGBUILD→AUR from release tarballs |
| `kache` | Local + CI compiler cache (rustc wrapper; `kunobi-ninja/kache-action@v1` in CI) |

## System deps — Linux dev (verified installed on this Arch/WSL box 2026-12-15)
```sh
sudo pacman -S --needed gcc pkgconf fontconfig wayland libxkbcommon \
  libxcb libxkbcommon-x11 vulkan-icd-loader libpipewire libxdo at-spi2-core clang
```
Debian/Ubuntu equivalents live in `docs/research/substrate.md`; CI images install these before `cargo build`.

## Build-environment gotchas (hit during scaffold, 2026-12-15)
- **Rust must be latest stable** — `gpui-macros` uses APIs stabilized after 1.95; the stale 1.95 stable failed with `E0658 trim_prefix_suffix`. `rustup update stable` → 1.100.1 fixed it. `rust-toolchain.toml` pins `stable` for this reason.
- **`libclang` is required** — `xcap`→`pipewire-sys`/`libspa-sys` run bindgen in their build scripts. No system `clang` on this box; `LIBCLANG_PATH` pointing at a dir containing `libclang.so` works (Swift toolchain has one: `~/.local/share/swiftly/toolchains/6.2.1/usr/lib`, self-contained, zero missing deps). Proper fix on Arch: `sudo pacman -S clang`. On CI images, install `clang`/`libclang` packages.
- **`ashpd` needs `default-features = false`** — its default enables `tokio`, while `gpui_platform_linux` enables `async-io` on the same `ashpd@0.13`; enabling both is a hard `compile_error!`. Inherit the runtime from gpui's enablement.
- `kache` wraps rustc via `~/.cargo/config.toml` (`rustc-wrapper = "kache"`); env vars passed at invocation DO reach build scripts under it. `KACHE_DISABLED=1` bypasses caching for a run.

## Build-environment gotchas — Windows (WI-0011, 2026-12-16)
- **`cargo xwin check/build --target x86_64-pc-windows-msvc` works from WSL** — first run downloads ~700MB MSVC CRT/SDK bundle. `gpui`'s build script needs an RC compiler for `gpui.rc`: `embed-resource` probes `llvm-rc` for `-msvc` targets but honors `RC_x86_64_pc_windows_msvc`/`RC` env vars — point it at GNU `windres` (`pacman -Sp mingw-w64-binutils` → mirror download → `tar -xf`, no sudo; shim at `.tools/usr/bin/x86_64-w64-mingw32-windres`).
- **xcap `Monitor` is `!Send` on Windows** (raw `HMONITOR` = `*mut c_void`) — keep enumeration + `capture_image()` inside the same `spawn_blocking` closure; never move a `Monitor` across threads.
- **raw-window-handle 0.6 `Win32WindowHandle.hwnd` is `NonZeroIsize`** → `.get()`; `windows-sys` 0.60 `HWND` is `*mut c_void` (was `isize` in ≤0.59).
- **SendInput can't cross integrity levels** — elevated targets need UIA `Invoke` or a `uiAccess="true"` manifest (requires signing + Program Files install). Elevated apps get `ax:false`-style degradation, not silent failure.
- **rdev's Windows hook can't see `LLKHF_INJECTED`** — echo suppression relies on the `dwExtraInfo` marker + `ActuationLog` correlation, same contract as Linux.
- **enigo `set_dpi_awareness()` is mandatory on Windows** — Per-Monitor-V2 or absolute coords DPI-virtualize on scaled displays. Called in `WindowsComputer::detect()`.
- **Native host smoke**: `wslpath -w` the exe path and run via `powershell.exe` — `OXDIVE_PROBE=1 oxdive.exe` prints caps (verified live: all legs true on Jesse's desktop).
- `windows-sys` + `uiautomation` are `[target.'cfg(windows)'.dependencies]`; `x11rb`/`xa11y`/`wl-cast`/`atspi` under `cfg(linux)` — keep new OS deps gated the same way or the unused-deps lint fires on the other target.

## Build-environment gotchas — macOS (WI-0014, 2026-12-16)

- **Floor is macOS 14 Sonoma** — ScreenCaptureKit is the only capture path (`CGDisplayCreateImage` died in macOS 26); CI `macos-latest` is 15+.
- **Three independent TCC grants**: Screen Recording (`core_graphics::access::ScreenCaptureAccess::preflight()` probe), Accessibility (`xa11y` provider-ctor error = untrusted; also gates CGEvent input), Input Monitoring (synchronous `CGEventTap::new` probe). All construction-time, non-prompting (`macos-permissions` ADR).
- **`CGEventTap::new` needs no runloop to probe** — `Result` is synchronous; rdev's `listen` blocks, so use the core-graphics ctor for probes.
- **enigo tags CGEvent user-data with `EVENT_MARKER`** — but rdev's `Event` never surfaces it. Suppression stays `ActuationLog` time-window on macOS too.
- **`PlatformWindow::set_input_region` is a trait no-op on macOS** — click-through is `-[NSWindow setIgnoresMouseEvents:]` via `AppKitWindowHandle`→`NSView`→`window` (`msg_send!`, typed `objc2-app-kit` where it covers the surface).
- **`WindowKind::PopUp` = NSPanel + NonactivatingPanel + NSPopUpWindowLevel + CanJoinAllSpaces** — proper overlay semantics, joins fullscreen spaces.
- **Grants bind to code signature** — unsigned dev builds re-prompt every rebuild; sign even dev builds (WI-15 owns signing).
- **`xa11y-macos` build script compiles `exception_safe.m` ObjC** — macOS toolchain required; no local compile on Linux (CI `check-macos-native` is the only compile host).
- **`enigo`'s `wayland` feature deps are `cfg(all(unix, not(macos)))`** — declaring `wayland` globally is harmless on macOS (no-op resolution).
- **`Selector::parse` DSL**: `role[attr*=v]` + ` `/`>` combinators — `computer/xa11y_select.rs` (cfg unix) maps `AxSelector`→string; `Role::from_snake_case` handles role normalization.
- **CGEventTap probe caveat**: `CGEventTap::new` succeeding requires the tap to be created on a thread with a runloop — our probe runs on whatever thread calls `probe_grants`; construction may legitimately fail headless → caps-false is the honest report.

## E2e testing convention (WI-0030, 2026-12-16)

- **`OXDIVE_TEST_DISPLAY=1` + `#[ignore]`** gates every display test; tests early-return without it. CI sets it under `dbus-run-session` + `xvfb-run` (linux) and on hosted `windows-latest` (real desktop).
- **`e2e_` name prefix** = session-loop e2e in `crates/oxdive/src/e2e.rs` — real `HostComputer` + `SessionLoop` + `testkit::ScriptedSession`. CI runs them filtered + serialized: `cargo test -p oxdive e2e_ -- --ignored --test-threads 1` (one virtual display can't host parallel pointer tests).
- **WSLg cannot run the frames test** — XWayland's root has no readable framebuffer (`xcb protocol error`); `has_frame` asserts are xvfb-CI-only by design. Move/deny/steer e2e DO run on WSLg (`DISPLAY=:0`); `pointer_pos` needs `xdotool` on PATH (`pacman -Sp xdotool` + `bsdtar -x` into `~/.local` for a no-sudo local copy; `libxdo.so` ships inside that package — set `LD_LIBRARY_PATH`).
- **Deny semantics bite scripted waves**: a denied consequential action drops its whole pending tail — a `done` action trailing a denied move in the SAME wave never runs; script a second wave (the provider's results re-prompt pops it) or the loop waits forever.
- **`testkit`** (`src/testkit.rs`, `#[cfg(test)]`) holds `ScriptedSession`/`Journal`/`ObsFacts`/`ScriptedUi`/`UiJournal` — journals `ReviewRequest`s typed, prompt observation facts (`has_frame`, dims, `has_ax`).
- **Live-model leg** (`e2e-live` job): `services.ollama` + `curl /api/pull` for `qwen3-vl:4b` (smallest tool-calling vision model — `--vision` needs a VL model or ollama rejects image parts), `continue-on-error: true`, asserts `mode: ToolCalls` + `Done` in the log only.
- **wiremock provider leg needs NO display** — keep such tests ungated (`provider/compat/tests.rs`), not behind `OXDIVE_TEST_DISPLAY`.
- **Granted-runtime harness (WI-0028)**: `packaging/macos/granted-check.sh` — doctor preflight → serialized e2e suite → report; prefers codesigned `dist/Oxdive.app`, falls back to cargo/terminal identity. CI `granted-macos-e2e` is `workflow_dispatch`-only on `[self-hosted, macOS]` — enroll a runner + GUI-session grants before dispatching. `mod e2e` now includes macos; `pointer_pos` uses `CGEvent::new(src).location()` (out-of-band from the enigo write path).
