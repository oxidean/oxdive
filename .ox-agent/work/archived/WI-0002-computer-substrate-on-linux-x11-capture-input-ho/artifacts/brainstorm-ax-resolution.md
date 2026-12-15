# Brainstorm — AxTarget resolution channel

**Question:** `Target::Ax` is tried first on every pointer action — how
does the Linux substrate resolve `AxSelector` to coordinates?

## Option A — AT-SPI2 tree walk + bounds (recommended)

Walk the atspi tree matching `role`/`name`/`path`/`bounds_hint`, read
the matched node's `GetExtents` (screen coords), dispatch pointer to
its center. Fallback: selector fails → `bounds_hint` if present →
error.

- + The contract demands Ax-first; AT-SPI is the only AX bus Linux has.
- + `atspi` crate covers proxy + tree; extents are screen-absolute →
  feeds enigo directly, no coordinate translation.
- − Toolkit coverage uneven (GTK strong, Qt variable, Electron okay-ish,
  raw X11 apps none) → must degrade to Point or fail loudly, which the
  schema already supports.
- − Registry must be running; absent bus → `ax: false` cap + Target::Ax
  returns a typed resolve error.

## Option B — pixel-only this WI (Ax resolves as error)

- + Smaller WI.
- − Contract says Ax is tried *first* — refusing to resolve it makes the
  dominant target path always error; providers would learn to never
  send Ax on Linux. Schema intent violated.

## Option C — OCR/vision-based AX emulation

- + Toolkit-agnostic.
- − Needs a vision model + infra that doesn't exist yet (that's
  WI-0013 GUI-model territory). Not substrate work.

**Lean: A** — with `bounds_hint` as the documented degradation rung and
`ComputerCaps.ax` gating.
