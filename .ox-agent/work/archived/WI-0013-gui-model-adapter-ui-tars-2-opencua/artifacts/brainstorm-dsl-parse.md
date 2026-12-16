# Cluster: DSL → ActionBatch translation

## DSL ops → Action variants (desktop, COMPUTER_USE_DOUBAO)
click→Pointer{click: left}, left_double→Pointer{click: double},
right_single→Pointer{click: right}, drag(start,end)→Drag,
hotkey('ctrl c')→Key{combo}, type(content)→Type (\n→enter? or literal),
scroll(point,direction)→Scroll, wait()→Wait(5000 default? model doc
says 5s), finished→Event::Done, call_user→? (see terminal cluster).

## Coordinate spaces — the risky part
- `<point>x y</point>` and `(x,y)` — UI-TARS emits in RESIZED model
  space. UI-TARS-1.5/2 feed images resized (max ~1280-1440w); coords
  must be scaled frame→display via the actual sent image dims, not
  the display's.
- `[x1,y1,x2,y2]` box variants (desktop SDK format) → center point.
- Options: (a) send native-res frame, trust model space == frame
  space, scale = frame_px→display_px (needs frame metadata per turn);
  (b) pre-resize frame to fixed 1000w before send → scale is constant
  and model-familiar. Lean: (b) — deterministic, matches training
  distribution, trivially testable.

## Multi-action lines
Model sometimes emits 2-3 actions — collect into one ActionBatch in
order (executor already batch-executes; same semantics).

## Parse strictness
Function-call syntax via a small hand parser (names + kwargs +
quoted strings + point/box terminals). Reject unknown ops — never
guess coordinates.
