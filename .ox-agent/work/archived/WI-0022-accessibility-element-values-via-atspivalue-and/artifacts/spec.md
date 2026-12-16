# WI-0022 spec — element values via AtspiValue

## Intent
Populate `AxNode.value` on the Linux AT-SPI leg from the
`org.a11y.atspi.Value` interface so sliders, spin buttons, progress
bars and friends carry their current scalar+range into `ax_text`.

## Contract

### Query pipeline (per walked node, inside `AtspiAx::walk`)
1. [VERIFIED] `value_likely(&role)` — pure predicate on the lowercased
   AT-SPI role name. False → `value: None`, zero extra IPC.
2. `proxy.proxies()` → `proxies.value()` — interface-membership
   check; `Err(InterfaceNotAvailable)` → `value: None`.
3. On a live `ValueProxy`: `text()`, `current_value()`,
   `minimum_value()`, `maximum_value()` — each under
   `tokio::time::timeout(IPC_TIMEOUT, _)`, each degrading
   independently to `None` on timeout/IPC error.
4. [VERIFIED] `format_value(text, cur, min, max) -> Option<String>` — pure:
   - non-empty `text` → that string;
   - else `cur` with both bounds → `"{cur} [{min}-{max}]"`;
   - else `cur` alone → `"{cur}"`;
   - else `None`.
   Floats rendered trimmed (`42`, `42.5`, not `42.000000`).
5. Any partial failure yields the deepest available form; total
   failure yields `value: None`. **A Value failure must never fail
   `walk`** — same contract as focus_path.

### Role gate set
`slider`, `progress-bar`, `spin-button`, `scroll-bar`, `level-bar`,
`entry`, `password-text`, `combo-box`, `rating`
(`atspivalue-role-gate` ADR). Role names are matched
case-insensitively with `-` normalized to ` ` — `get_role_name`
returns space-separated names on real bridges ("progress bar").

## Non-goals
- Text iface (full editable content) — different surface.
- UIA/macOS value parity — Linux-scoped item.
- `minimum_increment` — not carried in the string.

## Acceptance criteria
1. [VERIFIED] `value_likely` covers the 9-role set and rejects others —
   hermetic.
2. [VERIFIED] `format_value` produces all four forms; float trimming —
   hermetic.
3. [VERIFIED] Walk sets `value: None` for non-gated roles with zero added IPC
   (predicate is the only check) — code-reviewable.
4. [VERIFIED] Failure injection: Value calls fail/timeout → `value: None`,
   `walk` returns Ok — verified via degrade chain + gated test.
5. [VERIFIED] Existing tree tests stay green; `cargo test -p oxdive`,
   clippy `-D warnings`, fmt clean.
6. [VERIFIED] Live smoke: `oxdive run` session completes (WSLg degrade or
   populated values on a real session bus).

## Files
- `crates/oxdive/src/computer/linux/atspi.rs` — walk integration,
  `value_likely`, `format_value`, tests.
- `crates/oxdive-core/src/computer.rs` — doc comment only (declare
  the encoding form).
