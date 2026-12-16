# WI-0026 discovery — hold-to-speak + offline STT

## Existing (WI-0012)
`Chord(2)` press toggles `mic_active` via `VoiceController::toggle` —
the ADR deferred hold because "there are no key-release input events",
but `ChordTracker::feed` DOES see `KeyRelease` (clears held_mods,
rdev_events.rs:105-109) — it just emits nothing. The rdev substrate
carries release already; only the tracker→event mapping lacks it.
Portal side: ashpd `receive_deactivated` exists (GlobalShortcuts) —
the release signal exists there too, unwired.

`build_voice` (shell.rs:412) hard-errors "whisper engine not built" —
`LocalWhisper` (whisper-rs) is ADR-blessed but never landed.

## Gaps
1. `InputEvent` has no release variant — add `ChordRelease(u32)`,
   emitted only for `hold`-flagged chords when trigger OR a required
   modifier releases while the hold is active (any-part-release =
   natural PTT feel). `Chord.hold: bool`; mic chords set it.
   `feed` return type widens `Option<u32>`→`Option<InputEvent>`
   (internal; tests updated). `ChordRelease` is sacred-channel like
   `Chord` (blocking_send). Session ignores it; bar maps
   `ChordRelease(2)`→`mic_release` (explicit End, not toggle —
   press+release then = one utterance, strictly better than toggle).
2. `LocalWhisper` — whisper-rs as OPTIONAL dep + `voice-local`
   feature (build weight stays opt-in; cmake present on box).
   `OXDIVE_VOICE_WHISPER_MODEL` = ggml path; without the feature the
   engine flag errors "rebuild with --features voice-local".

## Seams
- `ChordTracker` (pure, hermetic) — the release state machine lives
  here; `classify_event`/`listen` just forward the new variant.
- `build_voice` engine-match arm gains the cfg-gated whisper branch.
- `MicEvent`/controller/capture untouched — Begin/End already right.
- Session `InputEvent` arms: `ChordRelease` must not hit `Chord(_)`'s
  ignore — explicit arm (enum is exhaustive-matched).
