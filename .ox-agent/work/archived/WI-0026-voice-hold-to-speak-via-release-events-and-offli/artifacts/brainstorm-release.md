# Brainstorm — release semantics shape

- **A. `InputEvent::ChordRelease(id)` + `Chord.hold` flag** — only
  hold-marked chords emit releases (mic only; summon/esc untouched).
  Release of trigger OR any required modifier ends the hold — natural
  PTT feel (finger slips off Ctrl first, still ends). Bar maps
  `ChordRelease(2)`→ explicit `mic_release` (End), keeping press=toggle
  working for one-shot callers while hold users get press-hold-speak.
  Tracker stores `active_hold` when a hold chord fires.
- B. Release fires only on trigger release — a mod-slip leaves capture
  recording until V released. Rejected: surprising runaway capture.
- C. Replace toggle with hold-only — breaks the documented toggle UX
  for single-press users. Rejected: hold ADDS, doesn't replace.

Recommendation: A.
