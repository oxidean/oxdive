# Brainstorm — overlay click-through on Windows

## Option A: exstyle helper via `windows` crate (recommended)

After `open_window` returns the GPUI window, pull the HWND via
`raw_window_handle()` (`Win32(Win32WindowHandle{hwnd})`), then
`SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED | WS_EX_TRANSPARENT
| WS_EX_NOACTIVATE)`.

- Pros: ~60 lines, no upstream dependency, works today; identical shape to
  the X11 `xcb-shape` helper; toggleable (clear the bits to make the window
  interactive — needed for the indicator/click-through lifecycle).
- Cons: raw Win32 in-tree (bounded unsafe); must re-apply if GPUI ever
  recreates the HWND (it doesn't — HWND is stable for window lifetime).

## Option B: patch GPUI upstream

Add `set_input_region`/click-through to `gpui_platform_windows` and submit
upstream.

- Pros: cleaner long-term.
- Cons: pre-1.0 upstream latency, we block on their review; still need the
  Win32 code either way — upstreaming just moves it. (Worth filing upstream
  later regardless.)

## Option C: DwmExtendFrameIntoClientArea / per-pixel alpha

Layered-window alpha tricks instead of exstyle.

- More machinery, worse semantics (alpha ≠ input passthrough). Rejected.

## Recommendation

Option A — `ui/overlay/windows_clickthrough.rs`, applied on window creation
for overlay windows, cleared when the bar must take focus.
