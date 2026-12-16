# WI-0019 ship readiness — perception: screenshot/cursor_position return real data

## What ships

`OutcomeData` payload (`Image{data_url}` / `Point{x,y}` / `Text`) on
`Outcome` + `ExecRecord::Executed` + `TurnResult.data`; substrate
`act()` interception for `Screenshot`/`CursorPosition` on all three
impls with honest `ok:false` degrade; compat delivers data on the user
turn (image part with vision, text note otherwise); enigo/portal
no-op arms removed. Commit `0de3bcf`.

## Release notes

- `screenshot` returns the captured frame (image part on vision
  endpoints; a text note otherwise) or `ok:false` "capture
  unavailable" on capture-less backends — instead of `ok:true` empty.
- `cursor_position` returns the real agent-cursor coordinates.
- `wait` reports its elapsed time.
- Misrouted perception actions now fail loudly (`Error::Unsupported`).

## Rollout evidence

- 225 tests green incl. 7 new (5 substrate + session + compat)
- AC6 live on WSLg+Ninfer: `x=1920,y=1080` coords; honest
  `xcap capture: xcb protocol error` screenshot failure the model
  reasoned on; session Done via BatchedTools
- fmt / clippy --all-targets / deny / doc / workspace-check green

## Rollback

`git revert 0de3bcf` — fields are additive; reverts to no-op
perception actions. No data/state migration.

## Outstanding gates

Ship approval (this request). None other.
