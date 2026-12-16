# Decision: Cmd-modifier chords on macOS

Status: accepted 2026-12-16 (WI-0014 specification).

## Decision

macOS chord map: `Cmd+Alt+Space` summon (id 0), Esc×2 stop (id 1),
`Cmd+Alt+V` voice (id 2) — Cmd replaces Ctrl vs the Linux/Windows
`Ctrl+Alt+…` map. `ChordTracker` unchanged (consumes platform-uniform
`rdev::Key`); the chord tables are per-platform literals.

## Rationale

- Ctrl+Alt+Space collides with nothing on macOS but Cmd+Space is
  Spotlight — a bare Cmd-chord is the bigger hazard; Cmd+Alt+… keeps
  two-modifier safety while matching the platform's modifier convention.
- Esc×2 is already platform-uniform.

## Rejected

- Keep `Ctrl+Alt+…` — foreign-feeling on macOS; Ctrl is not the
  primary modifier there.

## Risks

- `Cmd+Alt+V` proximity to `Cmd+V` paste — two-modifier shape still
  prevents accidental fires; user-configurable chords remain a future
  settings item.
