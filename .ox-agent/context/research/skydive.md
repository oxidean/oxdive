# Research: OpenAI Skydive (feature surface to match)

Skydive launched **December 14, 2026** inside the ChatGPT desktop app for macOS — the productized result of OpenAI's Oct 2025 acquisition of Sky.app (Software Applications Inc., the Workflow/Shortcuts team: Weinstein, Kramer, Beverett). macOS-only at launch; Windows "soon"; Pro 100/200/500 + Business Premium tiers; not on Plus.

## Feature surface (confirmed via OpenAI docs + hands-on press)

| Area | Behavior |
|---|---|
| Summon | Icon in ChatGPT sidebar + own dock icon + global hotkey (**⌃Space** default, user-configurable). Floating bar opens top-center, draggable to either top corner, minimizes on hotkey/X. |
| Input | Voice-first (raw audio streamed to model, no separate STT) OR typed text. `⌘D` toggles voice/typing. Mic permission optional. |
| Perception | **Continuous live video of the entire desktop** (~30fps capture, ~3–5 effective observed fps) streamed to the model while it acts. "Sees only what you can see." |
| Action | **Its own visible cursor** — click, type, scroll, navigate across all apps. Not sandboxed to one app. |
| Latency | Interleaved video+audio+reasoning in one model → **starts acting before you finish speaking**; sub-second reactions in demos (real-time 2048 play). |
| Overlay | Draws graphics/text/annotations on screen — circles, pointers, notes. Clearable by asking, or hover → X on the annotation. |
| Modes | **Guide** (point at the control, explain) vs **Do** (execute with its cursor). |
| Steering | Interruptible mid-action — keep talking/typing to redirect; "Keep focus in Skydive" lets you type while it controls other apps. **Esc×2 or Stop ends the task.** Moving your own mouse/typing pauses it; it can retake the pointer when you stop. |
| Sessions | Session-based, not always-on. Meter runs while listening OR acting — **background listening burns allowance**. Pause/resume; model-speed changes apply next session. |
| Memory | Persistent memory across sessions ("Reset Skydive's memory" in settings) + **custom instructions** (e.g., "use Apple Mail for email"). |
| Speed controls | Two independent axes: **Model speed** (Default / Fastest — Fastest = Pro 500 only) and **Action speed** (Deliberate/Balanced/Fast — cursor+typing speed). |
| Safety | Pauses a few seconds and **asks for review before consequential actions** (sending messages, deleting files). Warns user to watch before it sends/shares anything sensitive. |
| Metering | Shares ChatGPT Work/Codex allowance; usage notices at 10–40%, pause-and-confirm at 50%+, credits for overage. |
| Speed claims | >10× faster than prior computer use (some breakdowns: ~17× Default, ~26× Fastest response latency). OSWorld 2.1: ~2 min/task vs ~11 min. |

## Architecture (inferred — single-source reverse engineering + press)

- **Model:** GPT-6.1 Terra (GPT-6 family; tuned for speed over peak accuracy — OSWorld 74.2% vs Astra 80.9%).
- **Loop runs remotely in the cloud.** The Mac client handles: A/V capture, conversation state persistence, and executing `computer.commands`. Video+audio+thinking+actions **interleaved in one model** (Weinstein).
- **Transport:** WebRTC (H.264 video per third-party writeup); endpoint resembles `/realtime/sd` — Realtime-API-like but private divergent protocol with custom events `computer.commands` / `computer.command.results`.
- **Contrast:** Codex computer-use = local loop, model pulls screenshots + AX tree via tool calls. Skydive **pushes continuous A/V** — the speed claim is essentially this architecture.
- **Accessibility tree:** unknown whether it supplements the video (descriptions emphasize pure pixels).
- **Privacy:** no video/audio retention, no training — *except* safety-flagged sessions retain transcript + text summary of screen + action record. All processing cloud-side.

## Permissions (macOS 27.x)

Screen Recording (see) · Accessibility / "Device Control and Data Access" (act — macOS 27.3 splits into per-app "System & App Protection Override") · Microphone (voice only). All revocable in System Settings → Privacy & Security.

## What to copy vs. improve (for oxkite)

- **Match:** floating bar + hotkey summon, own cursor, live perception, steerable mid-run, overlay annotations, guide/do modes, Esc×2 stop, custom instructions, consequential-action review gate, two-axis speed control.
- **Differentiate:** (1) cross-platform from day one; (2) pluggable providers incl. local models (privacy — the #1 HN complaint was whole-desktop cloud video); (3) AX-tree-augmented perception (structured grounding → fewer misclicks, SkyDive's known weakness); (4) open tool/action protocol (their `computer.commands` is private); (5) delegated-agent mode — send the task to a real agent harness (Devin/Hermes) rather than only a direct model loop.
- **Honest gap:** we cannot replicate Terra's interleaved remote loop with generic providers. Our approximation = fast local observe→think→act loop + streaming + speculative action queue. Local GUI models (UI-TARS-2, OpenCUA) on the user's GPU are the speed path; cloud CUA APIs the capability path.

## Sources

openai.com/index/meet-skydive · help.openai.com/en/articles/20001745 · learn.chatgpt.com/docs/features/skydive · macstories.net (Sky preview + Skydive hands-on) · theverge.com/ai-artificial-intelligence/1055846 · axios.com/2026/12/15/openai-skydive-review · vanja.io/chatgpt-skydive (architecture) · teapawt.org/csparks1919 RE (WebRTC, /realtime/sd, computer.commands) · deploymentsafety.openai.com GPT-6.1-Terra addendum · HN item 50895017 (~1550pts) · microsoft/Hybrid-Computer-Use (prior-art Go AX+GUI substrate)
