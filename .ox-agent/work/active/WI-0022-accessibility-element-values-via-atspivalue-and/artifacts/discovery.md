# WI-0022 discovery — element values via AtspiValue

## The seam is already marked

`AtspiAx::walk` (`computer/linux/atspi.rs:154-160`) builds each `AxNode`
with `value: None` and a comment `// AtspiValue iface — later
refinement`. `AxNode.value` is `Option<String>` in
`oxdive-core/computer.rs:67` — "current value (text fields, sliders),
when exposed". The field is contract-declared but never populated on
any leg; `ax_text` serializes it for free (same wire path as
WI-0021's focus_path).

## atspi 0.30 API surface (verified in registry source)

- `ProxyExt::proxies()` on `AccessibleProxy` → `Proxies` — internally
  calls `get_interfaces()` (one IPC per node, uncached —
  `CacheProperties::No`).
- `proxies.value()` → `Result<ValueProxy>` gated by
  `Interface::Value` membership — returns
  `Err(InterfaceNotAvailable)` without touching the bus for objects
  that don't implement Value.
- `ValueProxy` methods: `current_value() -> f64`,
  `minimum_value()`, `maximum_value()`, `minimum_increment()`,
  `text() -> String` (human-readable representation, e.g. "45%").

## Cost shape — decision-driving fact

Walk currently does ~5 IPC calls per node (role, name, description,
extents, get_children). Naively adding `get_interfaces` + up to 4
Value calls to EVERY node inflates per-node latency inside a
budget-capped walk (MAX_NODES + IPC_TIMEOUT each). Options that
matter for brainstorm: gate the Value query by the node role
(slider/progressbar/spinbutton/entry-ish), always call
`get_interfaces` and let `proxies.value()` short-circuit, or a
role→"value-likely" predicate kept hermetic.

## Value string encoding — contract decision needed

`Option<String>` must carry current±range±text. Candidates:
prefer `text()` when non-empty else `"{cur} [{min}-{max}]"`-style
format; or raw `current` only (cheapest, loses slider range
context the model needs to actuate meaningfully).

## Scope edges

- Linux leg only — the item title says AtspiValue. Other legs have
  their own value surfaces (UIA RangeValuePattern, AXValue) but
  cross-leg parity was never claimed by the WI; note as
  follow-up if a consumer needs it.
- Failure must degrade to `value: None`, never fail `walk` —
  same contract as focus_path.
- Tests: the pure seams (role gate predicate, value-string
  formatter) are hermetically testable; bus-facing code is not
  (same mock limitation as WI-0021).
