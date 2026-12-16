# Brainstorm — the Outcome/TurnResult data contract

## Option A — tagged enum payload (recommended)

`Outcome.data: Option<OutcomeData>` where
`enum OutcomeData { Frame{..}, Point{x,y}, Text{..} }`; `TurnResult`
gains the same field (serializable — provider.rs already derives
Serialize on TurnResult). Perception actions fill it; actuation
actions leave `None`.

Pro: explicit wire shape for JsonPrompt (serializes naturally);
extensible (Text covers future data actions).
Con: new enum surface; serde tags bloat slightly.

## Option B — opaque JSON value

`data: Option<serde_json::Value>` — provider serializes whatever the
executor filled.

Pro: zero contract churn.
Con: loses type discipline; image bytes as JSON array is ugly — needs
a `{kind, ...}` convention anyway (that's Option A with worse types).

## Option C — reuse Observation

Return a full `Observation` per perception action.

Con: heavyweight — pulls displays/warnings per action; the
pull-perception contract should be the minimal datum.
