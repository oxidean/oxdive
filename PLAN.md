# OxDive — plan

A cross-platform (macOS / Windows / Linux) reverse-engineered equivalent of OpenAI's **Skydive** — "use your computer at the speed of thought" — written in **Rust** on **GPUI**, provider-agnostic by design (OpenAI, Devin, Hermes, any OpenAI-compatible endpoint, local GUI models), built under the **ox-agent** AI-SDLC pipeline.

Language decision: `.ox-agent/context/decisions/language-and-ui.md` (Rust+GPUI over the provisional Go choice — rationale + accepted risks). Crate index: `.ox-agent/context/standards/tech-stack.md`.

Research digests: `docs/research/skydive.md` (feature surface + reverse-engineered architecture), `docs/research/substrate.md` (per-OS substrate tech — the Go library list is superseded; the OS findings stand), `docs/research/providers.md` (provider protocols).

## 1. What Skydive is, in one line

Thin desktop client streams continuous screen video + mic audio to a remote interleaved model loop (GPT-6.1 Terra) which returns `computer.commands` the client executes with its own cursor — voice-first, steerable mid-action, draws annotations on your screen. macOS-only, ChatGPT Pro-only, cloud-only, OpenAI-only.

OxDive keeps the UX and the client architecture, and opens the two things OpenAI locked: the **OS** and the **agent provider**.

## 2. Feature-match target

| SkyDive capability | OxDive match |
|---|---|
| Hotkey-summoned floating bar (⌃Space) | Global hotkey (`rdev`) + frameless always-on-top GPUI bar window, systray presence |
| Sees screen continuously | `Computer::observe` — capture stream (`xcap`) **+ AX tree** (`xa11y`) — structured grounding, an improvement over pure pixels |
| Own cursor: click/type/scroll/navigate | `Computer::act` — canonical action protocol executed per-OS (`enigo`, `xa11y` AX actions) |
| Voice + typed input | Typed first; voice = streaming STT (`cpal` mic → provider audio or local whisper) → same prompt channel. Raw-audio-to-model only where provider supports it (Realtime API) |
| Acts before you finish speaking | Streaming input → speculative action queue; barge-in cancels/redirects |
| On-screen drawing/annotations/pointers | Overlay layer: `annotate {pointer,circle,draw,text,ttl}` + `clear_annotations`, hover-to-dismiss |
| Guide mode vs Do mode | Same two modes; guide = annotations + text only, no actuation |
| Steer mid-run / Esc×2 / Stop | Session steering (prompts queue mid-run), double-Esc cancel, Stop, user-input takeover detection → pause |
| Consequential-action review | Safety gate: actions tagged `consequential` (send/delete/purchase/credentials) pause for approval; per-domain policy rules |
| Custom instructions + memory | Per-profile custom instructions; session memory file, resettable |
| Action-speed control (Deliberate/Balanced/Fast) | Same knob → executor pacing |
| Model speed tiers | Provider/model selection replaces tier knob |
| Usage metering | Token/time accounting per provider where available (informational only) |
| Shared cursor takeover | Real separate cursor is a Skydive hardware-adjacent trick; we do logical ownership — actuation pauses while user input is active |

**Differentiators over SkyDive:** Windows + Linux at parity with macOS; local-model privacy path (the #1 community complaint about SkyDive); AX-augmented perception (fewer misclicks — SkyDive's known weakness); open action protocol; delegate-to-real-agent mode (Devin/Hermes can work the task *and* drive the desktop via MCP).

## 3. Architecture

```
┌─────────────────────── oxdive (one Rust binary per OS) ────┐
│  crates/oxdive        app entry — GPUI app, --daemon mode  │
│  crates/oxdive-ui     bar, transcript, permissions,        │
│                       overlay annotations, indicators      │
│  crates/oxdive-voice  cpal mic → STT/audio → prompt chan   │
│  crates/oxdive-agent  observe→think→act loop, steering,    │
│                       speculative queue, cancel            │
│  crates/oxdive-safety consequential gate, injection guard, │
│                       takeover detection                   │
│  crates/oxdive-computer  Computer trait — capture/input/ax │
│    ├── linux   xcap · enigo/XTest · wl-cast/portal · atspi │
│    ├── windows xcap DXGI · enigo/SendInput · uiautomation  │
│    └── macos   xcap/scap SCK · enigo/CGEvent · xa11y-macos │
│  crates/oxdive-provider  Provider trait                    │
│    ├── compat     OpenAI-compat tool loop (reqwest)        │
│    ├── acp        agent-client-protocol → devin/hermes/…   │
│    ├── devincloud REST sessions (delegated)                │
│    └── guimodel   UI-TARS/OpenCUA action parser            │
│  crates/oxdive-mcp    rmcp server — computer tools out     │
│                       (ACP agents + external tools)        │
│  crates/oxdive-action canonical action schema (serde;      │
│                       public MCP/tool contract)            │
└────────────────────────────────────────────────────────────┘
```

Two agent archetypes share the substrate:

- **Driver mode** (SkyDive's shape): built-in loop feeds observation frames to an OpenAI-compat/GUI model; tool calls → `Computer::act`.
- **Delegate mode** (our edge): an ACP agent (Devin local, Hermes, Codex…) or Devin Cloud session receives the task; OxDive's MCP tool server gives it `screenshot/click/type/…` so it can actually work the desktop. Permission requests route to the bar.

## 4. Repo layout

```
oxdive/
  Cargo.toml / Cargo.lock    # workspace
  rust-toolchain.toml        # channel = stable (GPUI tracks latest stable)
  crates/
    oxdive/                  # bin entry — GPUI app, --daemon headless mode
    oxdive-action/           # canonical action schema (public: MCP contract)
    oxdive-computer/         # Computer trait + linux/windows/macos impls
    oxdive-provider/         # Provider trait + 4 adapters
    oxdive-ui/               # GPUI views: bar, transcript, permissions, overlay
    oxdive-voice/            # cpal mic → STT/audio → prompt channel
    oxdive-mcp/              # rmcp server exposing computer tools
  docs/research/*.md         # the three digests
  .ox-agent/                 # scaffolded SDLC state
  PLAN.md
```

Rust stable via `rust-toolchain.toml`; crates.io deps only, pinned minors — GPUI upgrades are deliberate, not floating.

## 5. ox-agent work breakdown

Bootstrap: `git init` → `ox-agent init --integrate` → commit scaffold → seed `context/` (research digests → `context/`, this plan → `context/project.yaml` summary) → `ox-agent context index`. WIs then ride discover→brainstorm→specify→plan→implement→verify→ship.

Filed as `WI-0001`…`WI-0015` (same order as below).

| WI | Title | Depends on | Notes |
|---|---|---|---|
| WI-1 | Foundations: workspace layout, CI, clippy/lint, canonical action schema, Computer+Provider traits, fake computer for tests | — | **shipped** (WI-0001) — ADRs land here: action protocol, provider SPI, per-OS strategy |
| WI-2 | Computer substrate on **Linux** — X11 capture/input/hotkey first, Wayland portal+PipeWire best-effort | WI-1 | **shipped** (WI-0002) — `xcap` (XCB/PipeWire) + `enigo` XTest + `atspi`; `ashpd` portal for GNOME/KDE + `wl-cast` virtual-input on wlroots; WSLg dev loop |
| WI-3 | Overlay annotations + agent cursor indicator | WI-2 | ✅ shipped — LayerShell (Wayland) + PopUp/XShape (X11) per-display windows, GpuiOverlay channel, actuation indicator |
| WI-4 | Floating bar UI: summon, prompt field, session view, stop/pause | WI-2 | ✅ shipped — GPUI bar shell, `QuitMode::Explicit`, prompt field, live session view |
| WI-5 | Action executor + safety gate (consequential review, takeover detect, stop) | WI-1,WI-2 | **shipped** (WI-0005) — coordinate validation, action pacing knob |
| WI-6 | compat provider + tool loop → **first working agent** | WI-2,WI-5 | Ollama/Ninfer/OpenAI via `reqwest`; capability probe | ✅ shipped |
| WI-7 | Guide mode (annotate-only, no actuation) — **shipped** (WI-0007) | WI-3,WI-6 | cheap after 6 |
| WI-8 | ACP provider + MCP computer-tools server — **shipped** (WI-0008) | WI-5 | `agent-client-protocol` (process+stdio) + `rmcp`; devin acp, hermes acp, codex… via registry config |
| WI-9 | Devin Cloud delegated sessions — **shipped** (WI-0009) | WI-4 | REST poll → status surfacing |
| WI-10 | Session memory + custom instructions + steering polish — **shipped** (WI-0010) | WI-6 | steer queue, instructions.md, sessions journal |
| WI-11 | Second OS substrate (Windows) — **shipped** (WI-0011) | WI-2 | `xcap` DXGI/WGC + `enigo` SendInput + `uiautomation`; verified via cargo-xwin + live host probe; `check-windows-native` CI leg |
| WI-12 | Voice pipeline — **shipped** (WI-0012) | WI-6 | `cpal` + provider STT/audio vs local whisper; barge-in |
| WI-13 | GUI-model adapter (UI-TARS-2 et al.) — **shipped** (WI-0013) | WI-6 | local-speed path |
| WI-14 | Third OS substrate (macOS) — **shipped** (WI-0014) | WI-11 | `xcap`/`scap` SCK + `enigo` CGEvent + `xa11y-macos`; needs Mac access or CI runner; least-tested leg → spike first |
| WI-15 | Packaging/signing/notarize + permission onboarding UX — **shipped** (WI-0015) | per-OS WI | `cargo-dist` installers + `nfpm` deb/rpm/**archlinux** + **PKGBUILD→AUR**, signing, notarize, TCC walkthrough |

Sequencing: WI-1 → WI-2 → {WI-3, WI-4, WI-5} → WI-6 = **vertical slice on one OS**: hotkey → bar → prompt → model loop → cursor acts. Everything after is additive breadth.

### Backlog — post-v0 refinement (filed WI-0017…WI-0029)

Surfaced by the 2026-12-16 live smoke against `ninfer-serve` (qwen3.8-27b, OpenAI-compat, WSLg/X11) plus deferrals recorded during WIs. Evidence: `mode: JsonPrompt` (probe degraded on `tool_choice:"required"` → 400), blind session (xcap `xcb protocol error` on XWayland), review→approve→enigo actuation verified end-to-end (pointer moved to 200,200), bounds validation correctly refused an off-screen target.

| WI | Item | Evidence / rationale |
|---|---|---|
| WI-0017 | compat: resilient tool-mode probe (shipped) | Probe's `tool_choice:"required"` → ninfer 400 (`tool_choice_not_supported`) → false `JsonPrompt` degrade despite working native tools. Retry sans `tool_choice` (or `auto`) on 4xx; surface degradation reason |
| WI-0018 | substrate: `observe()` partial-failure degrade (shipped) | `c.frame().await?` propagates — a capture error drops the AX tree too; loop `.ok()` swallows silently. Degrade to `frame:None` + warn line |
| WI-0019 | perception: `screenshot`/`cursor_position` return real data (shipped) | Both are `ok:true` no-ops (`enigo_input.rs`); `TurnResult` has no data payload. Model called `screenshot`, got "ok", saw nothing |
| WI-0020 | compat: JsonPrompt schema communication + done ergonomics (shipped) | Addendum references the tool schema but `tools:None` is sent — model hallucinated `mouse_move`/`dx/dy` → `Action::Unknown` tolerated as ok. Inline variant names; make `done.summary` optional (bare `done` cost 2 corrective turns) |
| WI-0021 | AX: focus-path tracking | All three legs return `focus_path: None` (deferred at WI-2/11/14) |
| WI-0022 | AX: element values | `AtspiValue` iface unread on Linux; mac/win `value:None` parity |
| WI-0023 | safety: real focused-app identity for grants | `Grant.app` uses `"desktop"` placeholder — grants never scope to the focused app |
| WI-0024 | safety: halt chord during blocking stdin review | `ConsoleSink::review` blocks on `read_line` — Esc×2 can't interrupt a parked review (deferred WI-4) |
| WI-0025 | wayland portal leg completeness | Chord-only (no `Activity` signal), F-keys gap — mostly portal-API-inherent; document + implement what the portal allows |
| WI-0026 | voice: hold-to-speak + offline STT | Chords are press-only (no release event → substrate extension); whisper backend returns `Unsupported` — only OpenAI-compat STT works |
| WI-0027 | packaging: source-build `oxdive` PKGBUILD (shipped) | Only `oxdive-bin` (binary) PKGBUILD ships — add a `cargo build` source variant |
| WI-0028 | macOS granted-runtime validation (shipped) | CI verifies compile/lint/unit with TCC-degrade asserts; nobody has run the bar on a real Mac with grants — needs hardware/service runner |
| WI-0029 | session: result visibility before terminal `done` | A `done` in the same batch as a failing action hides the failure — the model declared success on a bounds-rejected move. Consider a post-actuation verify affordance |
| WI-0030 | CI e2e suite — scripted session + live-model leg (shipped) | WSLg blindness is environmental (XWayland has no framebuffer); CI already proves capture works under Xvfb. Add: (a) scripted-provider session e2e driving the real `SessionLoop`+substrate under xvfb asserting real frame bytes + pointer delta, (b) wiremock contract e2e, (c) non-blocking Ollama live-model leg |

## 6. Risks / honest limits

- **Speed parity is unreachable** with generic providers — Terra's interleaved stream is private. Mitigation: diffs not full frames, AX-grounding to skip screenshots, speculative action batching, GUI models for local latency.
- **Wayland is partial by nature** — GNOME/KDE capture+input needs portal+PipeWire+RemoteDesktop (`ashpd` + `pipewire`/`wl-cast` paths exist in Rust — better coverage than the Go options); no guaranteed always-on-top/global-hotkey/cursor-pos. Ship X11 + best-effort Wayland, document.
- **Linux-first dev loop runs on WSLg** — this box exposes Wayland + XWayland, so capture/input/overlay paths are testable locally; bare-metal GNOME/KDE/wlroots validation still required before release (global hotkey + always-on-top differ under WSLg).
- **macOS last** — can't be tested from this WSL box; needs hardware access from Jesse or CI runners. `xa11y-macos`/`objc2` AX is the least battle-tested leg — WI-14 spikes it.
- **GPUI is pre-1.0** — breaking API churn on upgrades; pin + upgrade deliberately, keep UI behind `oxdive-ui`. Overlay click-through/always-on-top flags verified per-OS in the WI-3 spike.
- **Prompt injection on screen content** is a live problem everywhere (Terra itself circumvents warnings 29.6% in max-effort evals) — our gate + domain policy is a mitigation, not a fix.
- **Rust build cost** — big dependency graph (GPUI + media + substrate); `kache` cache mitigates locally and in CI (`kunobi-ninja/kache-action@v1`).
