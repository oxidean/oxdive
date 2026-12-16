# WI-0026 plan

S1. `InputEvent::ChordRelease(u32)` in computer/mod.rs; `Chord.hold` +
    `active_hold` state + feed→`Option<InputEvent>` in rdev_events.rs;
    mic chords hold:true; listen() blocking-sends it. Tracker tests.
S2. Portal `receive_deactivated` → ChordRelease; session ignore arm;
    bar `ChordRelease(2)`→`mic_release` (explicit toggle(false)).
S3. LocalWhisper: optional `whisper-rs` + `voice-local` feature;
    cfg-gated impl (missing model → Err; buffered push/finish);
    build_voice whisper arm (feature-off → Unsupported hint).
    `cargo check --features voice-local`.
S4. Gates + commit.
