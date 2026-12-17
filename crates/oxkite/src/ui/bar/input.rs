//! `PromptInput` — the bar's single-line prompt field (bar-prompt-input
//! ADR). `PromptDoc` is the pure, testable document core; `PromptInput`
//! is the view implementing `EntityInputHandler` over it.
//!
//! UTF-16 at the trait boundary (IME contract), byte offsets inside —
//! conversions via `utf16_to_byte`/`byte_to_utf16`.

use std::ops::Range;

use gpui::{
    Bounds, Context, EntityInputHandler, FocusHandle, Pixels, UTF16Selection, Window, point, px,
};

/// Single-line prompt document — pure ops, no gpui types.
#[derive(Debug, Default)]
pub struct PromptDoc {
    /// Content (never contains '\n' — edits truncate).
    pub doc: String,
    /// Caret byte offset; when `selection` is empty, the caret sits
    /// at `selection.end` (or `.start` — they're equal).
    pub selection: Range<usize>,
    /// Which end the caret is anchored to for shift-select semantics.
    /// `false` = caret at selection.end.
    pub reversed: bool,
}

impl PromptDoc {
    /// Replace `range` (byte offsets, clamped to char boundaries) with
    /// `text` (truncated at the first newline — single-line contract).
    /// Collapses the selection to the end of the inserted text.
    pub fn edit(&mut self, range: Range<usize>, text: &str) {
        let text = match text.find('\n') {
            Some(i) => &text[..i],
            None => text,
        };
        let start = floor_char(&self.doc, range.start);
        let end = floor_char(&self.doc, range.end).max(start);
        self.doc.replace_range(start..end, text);
        let caret = start + text.len();
        self.selection = caret..caret;
        self.reversed = false;
    }

    /// Insert at the caret (replace selection if any).
    pub fn insert(&mut self, text: &str) {
        let sel = self.selection.clone();
        self.edit(sel, text);
    }

    /// Delete the selection, else the char before the caret.
    pub fn backspace(&mut self) {
        if self.selection.is_empty() {
            let c = self.selection.end;
            if c == 0 {
                return;
            }
            let start = prev_char(&self.doc, c);
            self.selection = start..c;
        }
        let sel = self.selection.clone();
        self.edit(sel, "");
    }

    /// Delete the selection, else the char after the caret.
    pub fn delete(&mut self) {
        if self.selection.is_empty() {
            let c = self.selection.end;
            if c >= self.doc.len() {
                return;
            }
            self.selection = c..next_char(&self.doc, c);
        }
        let sel = self.selection.clone();
        self.edit(sel, "");
    }

    /// Caret left one char (collapses selection to its start).
    pub fn move_left(&mut self) {
        if !self.selection.is_empty() {
            let s = self.selection.start;
            self.selection = s..s;
        } else {
            let c = prev_char(&self.doc, self.selection.end);
            self.selection = c..c;
        }
        self.reversed = false;
    }

    /// Caret right one char (collapses selection to its end).
    pub fn move_right(&mut self) {
        if !self.selection.is_empty() {
            let e = self.selection.end;
            self.selection = e..e;
        } else {
            let c = next_char(&self.doc, self.selection.end);
            self.selection = c..c;
        }
        self.reversed = false;
    }

    /// Caret to start/end.
    pub fn move_home(&mut self) {
        self.selection = 0..0;
        self.reversed = false;
    }
    pub fn move_end(&mut self) {
        let e = self.doc.len();
        self.selection = e..e;
        self.reversed = false;
    }

    /// Select all.
    pub fn select_all(&mut self) {
        self.selection = 0..self.doc.len();
        self.reversed = false;
    }

    /// Take the doc content if non-empty after trim; resets the field.
    /// `None` when there's nothing to submit.
    pub fn submit(&mut self) -> Option<String> {
        let text = self.doc.trim().to_string();
        if text.is_empty() {
            return None;
        }
        self.doc.clear();
        self.selection = 0..0;
        Some(text)
    }
}

fn floor_char(s: &str, byte: usize) -> usize {
    let mut b = byte.min(s.len());
    while b > 0 && !s.is_char_boundary(b) {
        b -= 1;
    }
    b
}

fn prev_char(s: &str, byte: usize) -> usize {
    let mut b = byte.saturating_sub(1);
    while !s.is_char_boundary(b) {
        b -= 1;
    }
    b
}

fn next_char(s: &str, byte: usize) -> usize {
    let mut b = (byte + 1).min(s.len());
    while b < s.len() && !s.is_char_boundary(b) {
        b += 1;
    }
    b
}

/// Byte offset → UTF-16 code-unit offset.
pub fn byte_to_utf16(s: &str, byte: usize) -> usize {
    s[..floor_char(s, byte)].encode_utf16().count()
}

/// UTF-16 code-unit offset → byte offset.
pub fn utf16_to_byte(s: &str, u16off: usize) -> usize {
    let mut units = 0;
    for (b, ch) in s.char_indices() {
        if units >= u16off {
            return b;
        }
        units += ch.len_utf16();
    }
    s.len()
}

/// The view holding the prompt document + focus. `render` paints it
/// into the bar view; `handler` builds the `ElementInputHandler` for
/// `window.handle_input` during paint.
pub struct PromptInput {
    pub doc: PromptDoc,
    pub focus: FocusHandle,
}

impl PromptInput {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            doc: PromptDoc::default(),
            focus: cx.focus_handle(),
        }
    }
}

impl gpui::Focusable for PromptInput {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl EntityInputHandler for PromptInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        _adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let start = utf16_to_byte(&self.doc.doc, range.start);
        let end = utf16_to_byte(&self.doc.doc, range.end);
        if end < start {
            return None;
        }
        Some(self.doc.doc[start..end].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let d = &self.doc;
        Some(UTF16Selection {
            range: byte_to_utf16(&d.doc, d.selection.start)..byte_to_utf16(&d.doc, d.selection.end),
            reversed: d.reversed,
        })
    }

    /// No marked-text (IME composition) support — honest stub.
    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        None
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let byte_range = range
            .map(|r| utf16_to_byte(&self.doc.doc, r.start)..utf16_to_byte(&self.doc.doc, r.end));
        match byte_range {
            Some(r) => self.doc.edit(r, text),
            None => self.doc.insert(text),
        }
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace_text_in_range(range, new_text, window, cx);
        if let Some(r) = new_selected_range {
            let s = utf16_to_byte(&self.doc.doc, r.start);
            let e = utf16_to_byte(&self.doc.doc, r.end);
            self.doc.selection = s..e.max(s);
        }
    }

    /// Caret rect approximated at 8px/char — enough for IME-free input.
    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let caret_u16 = range_utf16.start;
        let x = element_bounds.origin.x + px(caret_u16 as f32 * 8.0);
        Some(Bounds {
            origin: point(x, element_bounds.origin.y),
            size: gpui::size(px(1.0), element_bounds.size.height),
        })
    }

    fn character_index_for_point(
        &mut self,
        point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let idx = (point.x / px(8.0)) as usize;
        Some(utf16_to_byte(&self.doc.doc, idx))
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.doc.doc.encode_utf16().count())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_and_backspace() {
        let mut d = PromptDoc::default();
        d.insert("helo");
        d.insert("l");
        assert_eq!(d.doc, "helol");
        d.backspace();
        assert_eq!(d.doc, "helo");
        d.move_left();
        d.backspace();
        assert_eq!(d.doc, "heo");
    }

    #[test]
    fn multibyte_boundaries() {
        let mut d = PromptDoc::default();
        d.insert("héllo");
        d.move_left();
        d.backspace();
        assert_eq!(d.doc, "hélo");
        // A byte offset inside 'é' floors to its boundary — never panics.
        assert_eq!(floor_char(&d.doc, 2), 1);
    }

    #[test]
    fn selection_replaced_on_edit() {
        let mut d = PromptDoc::default();
        d.insert("hello");
        d.select_all();
        assert_eq!(&d.doc[d.selection.clone()], "hello");
        d.edit(d.selection.clone(), "bye");
        assert_eq!(d.doc, "bye");
        assert_eq!(d.selection.end, 3);
    }

    #[test]
    fn newline_truncates_paste() {
        let mut d = PromptDoc::default();
        d.insert("first\nsecond");
        assert_eq!(d.doc, "first");
    }

    #[test]
    fn submit_takes_and_clears() {
        let mut d = PromptDoc::default();
        assert_eq!(d.submit(), None);
        d.insert("  do the thing  ");
        assert_eq!(d.submit().as_deref(), Some("do the thing"));
        assert!(d.doc.is_empty());
        assert_eq!(d.selection.end, 0);
    }

    #[test]
    fn utf16_roundtrip() {
        let s = "héllo wörld";
        // 'é' is 1 utf16 unit; emoji is 2.
        let s2 = "a\u{1f600}b";
        assert_eq!(byte_to_utf16(s2, s2.len()), 4);
        assert_eq!(utf16_to_byte(s2, 3), 5);
        assert_eq!(utf16_to_byte(s, byte_to_utf16(s, 7)), 7);
    }

    #[test]
    fn delete_at_and_after_caret() {
        let mut d = PromptDoc::default();
        d.insert("abc");
        d.move_home();
        d.delete();
        assert_eq!(d.doc, "bc");
        d.delete();
        assert_eq!(d.doc, "c");
        d.delete();
        assert_eq!(d.doc, "");
        d.delete();
        assert_eq!(d.doc, ""); // caret at end — no-op
    }
}
