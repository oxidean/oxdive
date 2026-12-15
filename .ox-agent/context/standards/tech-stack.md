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
