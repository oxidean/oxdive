# Decision: OxKite naming canon — `oxkite` everywhere, `Oxkite` only for bundles

Status: decided (WI-0031 ADR, 2026-12-17)

## Context

The product renames from OxDive to OxKite. The `ox<x>` compact class
(`oxl`, `oxttp`) is lowercase-everywhere; `Ox-Agent` is the only
Pascal-Kebab member and has a hyphen.

## Decision

- `oxkite` (all lowercase) in every human-facing string: docs prose, bar
  title, package descriptions, kicker is `the kite`.
- `Oxkite` (title case) only where the platform mandates it: the macOS
  `Oxkite.app` bundle / `CFBundleName`, and similar future OS-forced
  TitleCase surfaces (Start Menu label, etc.).
- Code identifiers: `oxkite`, `oxkite_core`, `OXKITE_*` env prefix.
- Never `OxKite` — that casing is dead on arrival.

## Consequences

- One grep rule catches every violation; display and code stay aligned.
- macOS permission prompts show "Oxkite" (bundle name) — the only place a
  user sees the capitalized form.
