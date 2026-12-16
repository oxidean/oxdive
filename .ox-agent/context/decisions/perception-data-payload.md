# Decision: perception actions return a typed `OutcomeData` payload

Status: accepted 2026-12-16 (WI-0019 brainstorming).

## Decision

`Outcome` gains `data: Option<OutcomeData>`; `TurnResult` mirrors it.

```rust
pub enum OutcomeData {
    Frame(Frame),
    Point { x: i32, y: i32 },
    Text(String),
}
```

Perception actions (`Screenshot`, `CursorPosition`) fill it; actuation
actions leave `None`. `serde` tagging on `kind` keeps JsonPrompt wire
output legible; `Text` leaves room for future data actions.

## Why

- The model pulled a datum — the honest result carries it (or an
  honest `ok:false`), not an empty `ok:true`.
- An opaque `serde_json::Value` loses type discipline; a full
  `Observation` per action is the wrong (push) channel.
- `TurnResult` already serializes — the payload reaches both compat
  tool modes and ACP through the existing results channel.

## Rejected

- Opaque `Value` payload: a `{kind,...}` convention is the enum with
  worse types.
- Reuse `Observation`: heavyweight, conflates push/pull channels.
