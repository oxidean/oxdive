# Option analysis — module shape + threading

Where the pipeline lives and how pieces connect.

## Proposed shape (all options share)

```text
voice/mod.rs        — PttGate + pipeline wiring + MicEvent
voice/capture.rs    — cpal stream → resample 16k mono f32 → channel
voice/stt.rs        — SttEngine trait + OpenAiStt + (later) LocalWhisper
voice/ctrl.rs       — controller: MicEvent→capture→stt→steer_tx
```

`Session` trait gets NO audio method — provider-agnostic constraint
from discovery. The controller owns `steer_tx` (clone of the bar's).

## Option A — voice inside the bar process (RECOMMENDED)

Controller lives in `ui/bar/shell.rs` — cpal stream spawned on a
std::thread, transcripts arrive on a mpsc polled by the bar (like
done_rx) → `submit_prompt`. Same thread as start_session's spawn.
- ✅ Single process; steer_tx handoff trivial; bar shows state.
- ❌ cpal in the UI process — a capture stall could block... no, cpal
  callbacks run on cpal's own thread; the bar just polls a channel.

## Option B — standalone `oxdive voice` sidecar process

- ❌ IPC complexity for transcripts; bar integration needs sockets.

## Option C — inside SessionLoop (provider-adjacent)

- ❌ Violates provider-agnostic constraint; wrong layer.

## Config shape

`voice.enabled`, `voice.engine` ("openai"|"whisper"), `voice.ptt_chord`
in `SessionCfg.extra` — OXDIVE_* env or --set for the bar (same
indirection as instructions).

## Threading detail

cpal Stream owns the audio callback thread (required by cpal). It pushes
f32 frames to `mpsc::Sender<Vec<f32>>` (try_send, drop-oldest policy on
full — audio loss beats backpressure). A controller thread pulls frames,
gates via MicEvent state, feeds SttEngine, emits Transcript events.
Bar polls `transcript_rx.try_recv()` in its existing tick/watcher.
