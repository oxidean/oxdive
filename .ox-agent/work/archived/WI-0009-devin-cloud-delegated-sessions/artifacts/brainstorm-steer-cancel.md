# Option analysis — steer / cancel / lifecycle semantics

## Steer

### Option A — `POST /sessions/{id}/messages` with the raw text (RECOMMENDED)

The API auto-resumes suspended sessions. `steer()` = one POST, emit a
`Chunk` echo (bar convention: steer text already appears via the UI's
own echo — check; compat echoes through transcript as provider chunk,
delegated should do the same or rely on UI echo — spec decides).
- ✅ Direct SPI mapping.
- ❓ Endpoint shape to confirm in impl docs pass.

## Cancel

### Option A — remote cancel endpoint, fall back to local teardown (RECOMMENDED)

`cancel()` → best-effort `POST /sessions/{id}/suspend` (or whatever the
docs name it) → drop the poll task → `Status(Done)`-ish terminal. If
the endpoint call fails, still tear down locally and emit `Error`.
- ✅ Matches `Session::cancel`'s contract (stop the session).
- ⚠️ Exact endpoint unknown — impl verifies; degraded = local-only.

### Option B — local-only cancel (leave Devin running)

- ❌ Esc×2 must mean STOP — a session that keeps running remotely
  after the user killed it is a safety violation. Rejected.

## Prompt-after-create

If the loop ever calls `prompt()` on a live delegated session, treat it
as `steer` (same POST). Documented contract, one line of code.

## Lifecycle edge — session id unknown until first prompt

`cancel()` before `prompt()` = no-op + local teardown (no session_id
yet). `steer()` before `prompt()` = `Error` event (nothing to steer).

## Terminal status mapping (candidate — impl confirms enum names)

- `working`/`running` → `Acting`
- `suspended`/`blocked` (waiting on user) → `Paused`
- `finished`/`expired` → `Done{summary}`
- `error`/`failed` → `Error`
- unknown variants → `Thinking` + raw status text as Chunk (forward-
  compatible)
