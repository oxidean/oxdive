# WI-0026 spec — hold-to-speak + offline STT

## Contract
1. ✅ `Chord.hold: bool` (default false; mic chords true). When a hold
   chord's press fires, the tracker stores `active_hold=(id, trigger,
   mods)`; a `KeyRelease` of the trigger or any required modifier while
   active emits `InputEvent::ChordRelease(id)` and clears it.
   `ChordTracker::feed` returns `Option<InputEvent>`.
   `InputEvent::ChordRelease` is sacred-channel (blocking send).
2. ✅ `portal_listen` also streams `receive_deactivated` → `ChordRelease`.
3. ✅ `InputEvent` gains the variant; session ignores it (explicit arm);
   bar `ChordRelease(2)` → `mic_release` → `v.toggle(false)` +
   `mic_active=false` (explicit End, not toggle).
4. ✅ `LocalWhisper` (`whisper-rs`, optional dep + `voice-local`
   feature): `new(model_path)` errs if file missing; `push` buffers;
   `finish` runs `full()` on 16k mono f32 → `Final`. Non-feature
   build + `OXKITE_VOICE_ENGINE=whisper` → `Unsupported` with rebuild
   hint. `OXKITE_VOICE_WHISPER_MODEL` supplies the path.

## ACs
1. Hermetic tracker tests: hold fires release on trigger release AND
   on required-mod release; non-hold chords never emit release;
   release without active hold → nothing.
2. `classify_event` forwards `ChordRelease`; synthesized-echo
   suppression unchanged.
3. Session treats `ChordRelease` as ignorable input (no halt/review
   hijack); bar release path asserts `toggle(false)` — controller
   test seam covers Begin→End via explicit calls (existing tests).
4. `LocalWhisper` unit-testable seam (missing model → Err; push/
   finish buffer logic hermetic — whisper.cpp run behind feature is
   env-gated like display tests).
5. ✅ Feature-off build: `whisper` engine flag → clear Unsupported.
6. ✅ Gates: cargo test, clippy, fmt, deny; `voice-local` feature
   compiles (`cargo check --features voice-local`).

## Files
`computer/mod.rs` (enum), `computer/rdev_events.rs`,
`computer/linux/portal.rs`, `ui/bar/shell.rs`, `voice/stt.rs`,
`session.rs` (match arm), `Cargo.toml`.
