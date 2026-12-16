# Brainstorm — AxNode.value string encoding

## Problem
`value: Option<String>` must flatten ValueProxy's 5 fields into one
model-legible string. Consumers read it via `ax_text` serialization.

## Options

### A. current_value only — `"42"`
- + Cheapest: 1 IPC, smallest tokens.
- − Loses range ("42" of what? 0-50 vs 0-100 changes the action) and
  loses `text()` which often carries units/human form.

### B. text() preferred, numeric fallback (chosen)
Order: `text()` if non-empty → else `"{cur}"` if min==max==0 or
min/max error → else `"{cur} [{min}-{max}]"`. Examples:
- slider with text "45%" → `"45%"`
- slider without text → `"42 [0-100]"`
- spin button → `"3 [1-10]"`
- + text() IS the AT-SPI-sanctioned human representation (screen
  readers announce it) — inheriting it keeps semantics right.
- + Range in brackets is compact + unambiguous for actuation.
- − 2-3 IPC on Value nodes (text + cur + min + max = 4 worst case).

### C. Structured mini-JSON — `{"cur":42,"min":0,"max":100}`
- + Machine-precise.
- − AxNode.value is a String contract; JSON-in-string pushes parse
  burden onto every consumer/model prompt for a field that's meant
  to be read directly.

## Disagreement preserved
B costs more IPC than A but A's "42" is actively misleading for
bounded widgets — an agent told a slider is "42" can't pick a target
value without the range. B matches the screen-reader-shaped ground
truth the platform already maintains.

## Recommendation
B — text() preferred, `"cur [min-max]"` fallback. Formatter is a
pure fn on the 4 optional inputs → hermetically testable.
