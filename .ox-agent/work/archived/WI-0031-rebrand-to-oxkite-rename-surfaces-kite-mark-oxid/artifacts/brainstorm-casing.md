# Cluster: name casing canon

Family precedent: `oxl`, `oxttp` are lowercase-everywhere; `Ox-Agent` is
Pascal-Kebab `Ox-` + role. `oxkite` is the `ox<x>` compact class — no
hyphen, no internal capital in code or prose.

## Option A — `oxkite` everywhere (recommended)
- Code, crates, env vars, binary, docs prose: always `oxkite`.
- macOS bundle/app = `Oxkite.app` (CFBundleName `Oxkite`) — platform
  convention overrides (as `oxl` would still ship `Oxl.app`).
- Bar title text: `oxkite` lowercase — matches the understated mono-kicker
  voice (`the kite`, `the forge`); GPUI renders it literal.
- Pro: single rule, matches oxl/oxttp precedent, zero ambiguity for
  search/grep. Con: `Oxkite` vs `oxkite` split for the .app name is two
  spellings — but that's forced by platform convention anyway.

## Option B — `OxKite` display form
- Prose/title: `OxKite`; code stays `oxkite`.
- Pro: reads more "brand-name". Con: introduces a third casing, drifts
  toward the OxDive/SoyDive riff pattern; family compact names never do it.

## Option C — `Oxkite` display form
- Compromise; same third-casing problem, less symmetry.

**Recommendation: A** — `oxkite` (lowercase) in every human string; `Oxkite`
only where the OS forces a title-cased bundle name.
