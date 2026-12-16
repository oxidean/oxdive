# Option analysis — transcript delivery + mic surface

Where transcripts go and how the user toggles the mic.

## Delivery — one path (RECOMMENDED)

Transcript(final) → `steer_tx.send(text)` — the SAME channel WI-0010
built for typed steers. Semantics already correct:
- pre-run (no session): `submit_prompt` → `start_session(text)` — voice
  dictates the task.
- mid-run: `steer(text)` — barge-in redirect, exactly like typing.
- held-review/paused: queues, delivers after — same as typed.
- journal: loop echoes `> {t}` → memory captures voice steers free.

Zero SessionLoop changes. The voice module is a *producer*, like the
bar's prompt field.

## Mic toggle surface

### Option A — bar button only
- ✅ Simple; visible state.
- ❌ Voice is about not using your hands — a button you must click
  defeats push-to-talk's hold-to-speak.

### Option B — `Chord(2)` hold + bar button indicator (RECOMMENDED)
Substrate `InputEvent::Chord(2)` on press AND release (needs chord
press/release events — current chords may only report press!). Bar
shows a mic indicator row while capturing.
- ✅ Hands-free hold-to-speak via a real key.
- ⚠️ Requires press+release chord events — check substrate; if
  press-only, fall back to toggle (press=begin, press=end).

### Option C — dedicated mic hotkey separate from chord system
- ❌ Parallel hotkey machinery.

## Partial transcripts

Show partials in the bar transcript as a dimmed row? Only with
streaming STT; batch REST gives final-only. Defer — final-only for v1.
