# Cluster: theme port scope

Current bar/overlay = generic GitHub-dark constants. Oxidean tokens exist
in `oxidean.dev/src/styles/tokens.css` (dark palette + fonts + kicker style).

## Option A — palette + kicker now, fonts later (recommended)
- Swap view.rs/overlay consts to the dark token hexes: bg `#121212`, panel
  `#1b1d21`, border `#3f434c`, fg `#f0f3f6`, muted `#9da7b3`, primary/user/
  caret `#ff7b4a`, destructive `#f85149`, success `#3fb950`, warn `#d29922`,
  steel `#9aa4b2`; bar title → `oxkite` + `the kite` kicker line.
- Fonts deferred: GPUI uses bundled/system stacks; pulling Sora woff2 into
  the binary is a separate decision (binary size, font fallback on all 3
  OSes). Recorded as a follow-up.
- Pro: whole visual identity lands in one diff, no new deps. Con: type
  still system sans until the font WI.

## Option B — palette + bundle Sora/Source Sans now
- GPUI can load embedded fonts; +~300KB, three-OS font-path risk; also
  mono stack for kickers stays system anyway.

## Option C — accent-swap only
- Keeps GitHub-dark chrome; half a rebrand.

**Recommendation: A.**
