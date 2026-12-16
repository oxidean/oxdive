# Option cluster — TCC identity paths

## Option A: terminal-identity (dev path)
cargo build/test inherits the terminal's TCC identity. Docs tell the
operator to grant the TERMINAL app (Terminal/iTerm) Screen Recording +
Accessibility + Input Monitoring. Prompts appear on first run.
+ zero packaging; works today on any dev Mac
- grants bind to the terminal — subtle; prompts may target Terminal
  not oxdive (confusing first-timers)
## Option B: signed .app (WI-0015 bundle)
bundle.sh produces a signed .app; TCC binds stably to its signing
identity. Harness prefers .app when a cert is configured.
+ stable grants; matches the shipped artifact
- needs a real signing cert (ops prerequisite Jesse may not have yet)
## Recommendation: support BOTH — script tries .app when present/signed,
falls back to cargo-dev path; docs name the terminal-identity caveat
explicitly.
