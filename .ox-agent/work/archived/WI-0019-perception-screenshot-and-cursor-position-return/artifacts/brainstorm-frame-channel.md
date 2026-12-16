# Brainstorm — how the screenshot frame reaches the model

## Option A — image content part (recommended)

Compat tool-result gains `Part::image(frame_data_url(f))` — same
encoder as the obs path. Matches how the observation frame already
reaches the model; vision-capable endpoints see real pixels.

JsonPrompt mode: frames can't be image parts → degrade to a text note
`"screenshot captured (PNG WxH) — frame bytes not carried in
JsonPrompt mode"` OR embed data-url in text (works but burns context;
decide by size cap).

## Option B — frame reference + re-observe

Screenshot action just triggers storing the frame; model must
re-observe. Con: the model explicitly pulled a screenshot — telling
it "re-observe" is a worse contract than delivering the pull.

## Frame selection

`capture.frame(display_id)` — which display? Use the primary/first
display (matches observe()'s `displays.first()` choice); per-display
selection is a non-goal.
