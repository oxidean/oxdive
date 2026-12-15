# OxDive — plan

A cross-platform (macOS / Windows / Linux) reverse-engineered equivalent of OpenAI's **Skydive** — "use your computer at the speed of thought" — written in **Go**, provider-agnostic by design (OpenAI, Devin, Hermes, any OpenAI-compatible endpoint, local GUI models), built under the **ox-agent** AI-SDLC pipeline.

Research digests: `docs/research/skydive.md` (feature surface + reverse-engineered architecture), `docs/research/substrate.md` (per-OS Go tech), `docs/research/providers.md` (provider protocols).

## 1. What Skydive is, in one line

Thin desktop client streams continuous screen video + mic audio to a remote interleaved model loop (GPT-6.1 Terra) which returns `computer.commands` the client executes with its own cursor — voice-first, steerable mid-action, draws annotations on your screen. macOS-only, ChatGPT Pro-only, cloud-only, OpenAI-only.

OxDive keeps the UX and the client architecture, and opens the two things OpenAI locked: the **OS** and the **agent provider**.

## 2. Feature-match target

| SkyDive capability | OxDive match |
|---|---|
| Hotkey-summoned floating bar (⌃Space) | Global hotkey + frameless always-on-top bar (Wails v3), systray presence |
| Sees screen continuously | `Computer.Observe` — screenshot stream (per-OS capture) **+ AX tree** (structured grounding — an improvement over pure pixels) |
| Own cursor: click/type/scroll/navigate | `Computer.Act` — canonical action protocol executed per-OS |
| Voice + typed input | Typed first; voice = streaming STT (provider audio or local whisper) → same prompt channel. Raw-audio-to-model only where provider supports it (Realtime API) |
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
┌──────────────────────────── oxdive (one Go binary per OS) ─┐
│  cmd/oxdive                                                │
│  internal/ui        floating bar, transcript, permissions  │
│  internal/overlay   annotations, fake-cursor, indicators   │
│  internal/hotkey    global summon shortcut                 │
│  internal/voice     mic capture → STT/audio → prompt chan  │
│  internal/session   conversation state, memory, instr.     │
│  internal/agent     observe→think→act loop, steering,      │
│                     speculative queue, cancel              │
│  internal/safety    consequential gate, injection guard,   │
│                     takeover detection                     │
│  internal/computer  Computer iface — capture/input/ax      │
│    ├── darwin   sckit-go · input-go · kinax-go             │
│    ├── windows  go-mswin/screencapture · robotgo · UIA     │
│    └── linux    kbinani/x11 · XTest/portal · AT-SPI/dbus   │
│  internal/provider                                         │
│    ├── compat     OpenAI chat/resp tool-loop (+Anthropic)  │
│    ├── acp        acp-go-sdk → devin/hermes/codex/claude…  │
│    ├── devincloud REST sessions (delegated)                │
│    └── guimodel   UI-TARS/OpenCUA action-format parser     │
│  internal/mcpserver  expose computer tools over MCP        │
│                     (ACP agents + external tools consume)  │
└────────────────────────────────────────────────────────────┘
```

Two agent archetypes share the substrate:

- **Driver mode** (SkyDive's shape): built-in loop feeds observation frames to an OpenAI-compat/GUI model; tool calls → `computer.Act`.
- **Delegate mode** (our edge): an ACP agent (Devin local, Hermes, Codex…) or Devin Cloud session receives the task; OxDive's MCP tool server gives it `screenshot/click/type/…` so it can actually work the desktop. Permission requests route to the bar.

## 4. Repo layout

```
oxdive/
  go.mod                     # module github.com/oxidean/oxdive
  cmd/oxdive/main.go         # app entry (wails3 app or headless --daemon)
  internal/{ui,overlay,hotkey,voice,session,agent,safety,computer,provider,mcpserver}
  pkg/action/                # canonical action schema (public: MCP contract)
  docs/research/*.md         # the three digests
  frontend/                  # wails3 webview (bar + transcript)
  .ox-agent/                 # scaffolded SDLC state
  PLAN.md
```

Go 1.26+, `CGO_ENABLED=0` targets wherever backend libs allow (robotgo tag-selectable, KinKit purego).

## 5. ox-agent work breakdown

Bootstrap: `git init` → `ox-agent init --integrate` → commit scaffold → seed `context/` (research digests → `context/`, this plan → `context/project.yaml` summary) → `ox-agent context index`. WIs then ride discover→brainstorm→specify→plan→implement→verify→ship.

Filed as `WI-0001`…`WI-0015` (same order as below).

| WI | Title | Depends on | Notes |
|---|---|---|---|
| WI-1 | Foundations: module layout, CI, lint, canonical action schema, Computer+Provider ifaces, fake computer for tests | — | ADRs land here: action protocol, provider SPI, per-OS strategy |
| WI-2 | Computer substrate on **Linux** — X11 capture/input/hotkey first, Wayland portal+PipeWire best-effort | WI-1 | All flavours (X11 full, Wayland documented gaps); WSLg dev loop |
| WI-3 | Overlay annotations + agent cursor indicator | WI-2 | annotate/clear actions, hover-dismiss |
| WI-4 | Floating bar UI: summon, prompt field, session view, stop/pause | WI-2 | Wails v3 pinned; Windows transparency×click-through pitfall |
| WI-5 | Action executor + safety gate (consequential review, takeover detect, stop) | WI-1,WI-2 | coordinate validation, action pacing knob |
| WI-6 | compat provider + tool loop → **first working agent** | WI-2,WI-5 | Ollama/Ninfer/OpenAI; capability probe |
| WI-7 | Guide mode (annotate-only, no actuation) | WI-3,WI-6 | cheap after 6 |
| WI-8 | ACP provider + MCP computer-tools server | WI-5 | devin acp, hermes acp, codex… via registry config |
| WI-9 | Devin Cloud delegated sessions | WI-4 | REST poll → status surfacing |
| WI-10 | Session memory + custom instructions + steering polish | WI-6 | steer-mid-run queue, Esc×2 |
| WI-11 | Second OS substrate (Windows) | WI-2 | DXGI + SendInput + UIA; testable via host |
| WI-12 | Voice pipeline | WI-6 | provider STT/audio vs local whisper; barge-in |
| WI-13 | GUI-model adapter (UI-TARS-2 et al.) | WI-6 | local-speed path |
| WI-14 | Third OS substrate (macOS) | WI-11 | sckit-go/input-go/kinax-go; needs Mac access or CI runner |
| WI-15 | Packaging/signing/notarize + permission onboarding UX | per-OS WI | GoReleaser: nfpm deb/rpm/**archlinux** + **PKGBUILD→AUR**, NSIS, notarize, TCC walkthrough |

Sequencing: WI-1 → WI-2 → {WI-3, WI-4, WI-5} → WI-6 = **vertical slice on one OS**: hotkey → bar → prompt → model loop → cursor acts. Everything after is additive breadth.

## 6. Risks / honest limits

- **Speed parity is unreachable** with generic providers — Terra's interleaved stream is private. Mitigation: diffs not full frames, AX-grounding to skip screenshots, speculative action batching, GUI models for local latency.
- **Wayland is partial by nature** — GNOME capture needs portal+PipeWire (no pure-Go consumer yet — may need a small CGO shim or external helper); no guaranteed always-on-top/global-hotkey/cursor-pos. Ship X11 + best-effort Wayland, document.
- **Linux-first dev loop runs on WSLg** — this box exposes Wayland + XWayland, so capture/input/overlay paths are testable locally; bare-metal GNOME/KDE/wlroots validation still required before release (global hotkey + always-on-top differ under WSLg).
- **macOS last** — can't be tested from this WSL box; needs hardware access from Jesse or CI runners.
- **Prompt injection on screen content** is a live problem everywhere (Terra itself circumvents warnings 29.6% in max-effort evals) — our gate + domain policy is a mitigation, not a fix.
- **Wails v3 overlay on Windows** has the transparency×click-through bug class — spike early (WI-3) before committing the bar to it.
