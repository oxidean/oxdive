# Decision: pulled screenshots reach the model as image parts

Status: accepted 2026-12-16 (WI-0019 brainstorming).

## Decision

`Screenshot` on a capture-capable backend captures
`frame(displays.first().id)` — the same primary-display choice
`observe()` makes — and the datum rides the user turn that follows
the round's tool results, as `Part::image(frame_data_url(f))`, the
identical encoder the observation path uses. **Not** the
`tool`-role message: compat endpoints treat tool messages as
text-only — an image part there is a wire risk; the user-message
parts channel already carries obs frames in both modes. Without
vision the image degrades to a text note (`screenshot captured
(PNG WxH)`); frame bytes do not ride the text-only mode (context
cost); the model there relies on AX.

`CursorPosition` serializes `x=.., y=..` text in both modes.

## Why

- The observation path already proves image-part delivery works on
  vision endpoints — reusing it keeps one wire convention.
- Pulling a screenshot and answering "re-observe" is a broken
  contract — the pull must deliver the datum or an honest failure.
- Embedding data-urls into JsonPrompt text burns context for a mode
  whose model can't see pixels anyway.

## Rejected

- Store-and-reobserve: the pull contract must deliver.
- Per-display selection: non-goal; primary display matches observe().
