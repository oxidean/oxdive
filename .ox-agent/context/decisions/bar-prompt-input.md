# Decision: prompt field = single-line EntityInputHandler

Status: accepted 2026-12-15 (WI-0004 specification).

## Decision

- The prompt field is a real `EntityInputHandler` implementation over a
  single-line `String` document: caret + selection, `replace_text_in_range`,
  `text_for_range`, `bounds_for_range`; Enter submits via `on_action`,
  Esc hides the bar.
- **Single-line semantics**: `\n`/paste newlines submit-trim to the
  first line — the bar is a summonable one-shot prompt, not an editor.
- **IME stubs are honest**: `marked_text_range` → `None`,
  `unmark_text` no-op — declared unsupported, not faked.
- Testable core extracted: `edit(range, text)`/`submit()` helpers pure
  over the document — IME plumbing stays thin.

## Rationale

- GPUI 0.3 ships no TextInput widget; key-handler char-append has no
  selection, paste, or cursor correctness.
- The trait contract is ~10 methods — tractable for v1 and correct
  where it matters (selection, delete, paste single-line).

## Rejected

- Minimal key handler (push chars on KeyDown) — no selection/paste,
  breaks on non-char keys, fragile.
- Multiline field — outside the bar's shape; the `run` CLI handles
  long tasks.

## Risks

- `bounds_for_range` must return caret rects for IME positioning —
  implemented as caret-only (start of range); acceptable for the
  honest no-marked-text stub.
