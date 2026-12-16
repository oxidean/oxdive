# Decision: click-through overlay via SetWindowLongPtr exstyle helper

Status: accepted 2026-12-15 (WI-0011 brainstorming).

## Decision

Overlay click-through on Windows is a small helper
(`ui/overlay/clickthrough` or platform module): take the HWND from
`raw_window_handle()` (`Win32(Win32WindowHandle{hwnd})` after
`HasWindowHandle`), apply
`SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED | WS_EX_TRANSPARENT
| WS_EX_NOACTIVATE)` for click-through, and provide the inverse to clear
the bits when a window must take input (bar focus).

## Rationale

- `gpui_platform_windows` has no `set_input_region` analogue — verified
  in source; the Win32 exstyle bits are the canonical mechanism.
- Mirrors the X11 `xcb-shape` helper: same trait boundary, same
  call-site shape, ~60 lines of bounded unsafe.
- HWND identity is stable for the window's lifetime, so one-shot
  application at creation is correct.

## Rejected alternatives

- Upstream GPUI patch — correct long-term move (worth filing), but
  pre-1.0 review latency blocks this WI.
- DWM per-pixel alpha tricks — wrong mechanism (alpha ≠ input
  passthrough).

## Risks

- `unsafe` Win32 calls — contained to one module, reviewed.
