# ADR: validation scope — reuse the e2e suite, no reduced smoke

## Decision
Granted validation = the existing e2e suite (scripted session loop,
frames+pointer asserts, denial path, ax-only) plus doctor preflight.
No separate minimal smoke is created.

## Rationale
The session-loop e2e IS the meaningful granted-runtime check — it
exercises observe→prompt→gate→review→act on the real substrate. A
reduced capture+move smoke would duplicate a strict subset and tempt
future drift between "real" and "smoke" coverage.

## Consequences
- e2e cfg widens to macos; ungranted runs keep self-skipping
  (caps check), so hosted CI stays green unchanged.
