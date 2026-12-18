# oxkite

Cross-platform (Linux / Windows / macOS) desktop agent in Rust on GPUI — a reverse-engineered equivalent of OpenAI's Skydive: a hotkey-summoned agent that sees your screen, acts with its own cursor, and can be steered mid-run.

Provider-agnostic by design: OpenAI, Devin, Hermes, and any OpenAI-compatible endpoint (Ollama, Ninfer, LiteLLM, vLLM), plus local GUI models.

Status: pre-release — all planned work items shipped; CI green on Linux,
Windows, and macOS legs incl. scripted + live-model e2e. See
[PLAN.md](PLAN.md), `docs/research/` for the feature-match target and
architecture, `docs/test-plan.md` for the testing map, and
`docs/manual-testing.md` for the first-run checklist.

> Formerly **OxDive**. The rename changed the binary (`oxdive` → `oxkite`),
> config dir (`~/.config/oxdive` → `~/.config/oxkite`), and every
> `OXDIVE_*` env var (`OXKITE_*`) — no compatibility shim, so rename any
> env you had set.
