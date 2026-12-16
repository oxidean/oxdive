# Decision: Rust + GPUI

Status: accepted 2026-12-15. Supersedes the provisional Go choice from the initial PLAN.md draft.

## Decision
OxDive is a Rust workspace. The UI framework is **GPUI** (`gpui` + `gpui_platform`).

## Rationale
- **UI is the differentiator.** SkyDive's signature surface is a floating bar plus overlay annotations and indicators. Go's native desktop UI options (Wails webview, Fyne, Gio) are weak for overlay/annotation work; GPUI is purpose-built, GPU-accelerated, ships on macOS/Windows/Linux/WASM, and Zed's own agent panel is ACP-in-GPUI — our exact integration pattern, with reference source to read.
- **First-party ACP SDK.** `agent-client-protocol` is the official Rust SDK (powers Zed's external-agent integration): client spawning, sessions, permission requests, MCP-over-ACP. The ACP provider adapter is nearly turnkey; the Go ACP SDK is thinner.
- **Substrate maturity is equal or better than the Go ports.** `xcap`/`enigo`/`atspi`/`uiautomation` are established; `xa11y` gives a unified cross-platform AX client purpose-built for computer-use agents — the riskiest component from the research phase collapses into one crate.
- **Latency path.** Local GUI models + media pipelines favor Rust (`webrtc` crate, `gstreamer-rs`, `ffmpeg-next`, `candle`).
- **Build cache.** `kache` gives content-addressed, zero-copy reuse across worktrees — Rust compile times stay civilized.

## Rejected alternatives
- **Go + Wails/Fyne** — original choice; adequate for a headless substrate, weak for the UI surface. The Go substrate research (`docs/research/substrate.md`) remains valid as an OS-primitives reference — those APIs are language-agnostic.
- **egui / iced / Tauri** — egui and iced are solid, but GPUI's agent+ACP lineage and overlay polish fit better; Tauri is a webview and re-introduces the JS↔native bridge complexity Wails had.

## Risks accepted
- GPUI is pre-1.0 with breaking API churn → pin versions, upgrade deliberately, keep UI behind the `oxdive-ui` boundary.
- GPUI tracks latest stable Rust → `rust-toolchain.toml` pins `stable`.
- macOS AX via `xa11y-macos`/objc2 is the least battle-tested leg → WI-0014 carries a spike.
- Overlay click-through / always-on-top semantics differ per OS → WI-0003 spikes them before the bar UI commits.
