//! In-block text selection for [`EditBuffer`].
//!
//! The selection is the span between `anchor` and `cursor`, in chars.
//! `Shift+arrow` extends it, any plain movement clears it (see the
//! movement methods in the parent module), and the edit ops in the
//! parent module replace or delete it before doing their own work.

use super::EditBuffer;
use std::ops::Range;

impl EditBuffer {
    /// The selected char range, or `None` when nothing is selected.
    ///
    /// An anchor equal to the cursor, or past the end of the buffer
    /// (stale after a direct `chars` edit), is no selection.
    pub fn selection(&self) -> Option<Range<usize>> {
        let anchor = self.anchor?;
        if anchor == self.cursor || anchor > self.chars.len() || self.cursor > self.chars.len() {
            return None;
        }
        Some(anchor.min(self.cursor)..anchor.max(self.cursor))
    }

    /// Drop the selection, leaving the cursor where it is.
    pub fn clear_selection(&mut self) {
        self.anchor = None;
    }

    /// Collapse the selection onto its start (`to_start`) or end.
    /// Without a selection this is a no-op.
    pub fn collapse_selection(&mut self, to_start: bool) {
        if let Some(r) = self.selection() {
            self.cursor = if to_start { r.start } else { r.end };
        }
        self.anchor = None;
    }

    /// Extend the selection one char to the left.
    pub fn extend_left(&mut self) {
        self.extend_with(Self::move_left);
    }

    /// Extend the selection one char to the right.
    pub fn extend_right(&mut self) {
        self.extend_with(Self::move_right);
    }

    /// Extend the selection to the start of the current line.
    pub fn extend_home(&mut self) {
        self.extend_with(Self::move_home);
    }

    /// Extend the selection to the end of the current line.
    pub fn extend_end(&mut self) {
        self.extend_with(Self::move_end);
    }

    fn extend_with(&mut self, step: fn(&mut Self)) {
        let anchor = match self.selection() {
            Some(_) => self.anchor,
            None => Some(self.cursor),
        };
        step(self);
        self.anchor = anchor.filter(|a| *a != self.cursor);
    }

    /// The selected text, or `None` when nothing is selected.
    pub fn selected_text(&self) -> Option<String> {
        self.selection().map(|r| self.chars[r].iter().collect())
    }

    /// The buffer cut around the selection as `(before, selected,
    /// after)`, or `None` when nothing is selected. The shape
    /// `outl_md::link_over_selection` takes.
    pub fn split_selection(&self) -> Option<(String, String, String)> {
        let r = self.selection()?;
        Some((
            self.chars[..r.start].iter().collect(),
            self.chars[r.clone()].iter().collect(),
            self.chars[r.end..].iter().collect(),
        ))
    }

    /// Wrap the selection in the Markdown delimiter `ch`, keeping the
    /// inner text selected so a second keystroke gives `**x**` or
    /// `[[x]]`. Returns `false`, changing nothing, without a selection
    /// or when `ch` is not a delimiter.
    ///
    /// The delimiter set mirrors `wrapSelectionWithTyped` in
    /// `@outl/shared/autocomplete`.
    pub fn wrap_selection(&mut self, ch: char) -> bool {
        let close = match ch {
            '*' | '_' | '~' | '`' => ch,
            '[' => ']',
            _ => return false,
        };
        let Some(r) = self.selection() else {
            return false;
        };
        self.chars.insert(r.end, close);
        self.chars.insert(r.start, ch);
        self.anchor = self.anchor.map(|a| a + 1);
        self.cursor += 1;
        true
    }

    /// Replace the selection with `text`, leaving the cursor after it.
    /// Without a selection this is a plain insert at the cursor.
    pub fn replace_selection(&mut self, text: &str) {
        self.delete_selection();
        let at = self.cursor;
        let inserted: Vec<char> = text.chars().collect();
        let n = inserted.len();
        self.chars.splice(at..at, inserted);
        self.cursor = at + n;
    }

    /// Delete `n` chars before the cursor, the way an autocomplete erases
    /// its trigger. A live selection is dropped first: left alone, the
    /// first `delete_back` would remove the selection instead of one
    /// trigger char.
    pub fn erase_before_cursor(&mut self, n: usize) {
        self.clear_selection();
        for _ in 0..n {
            self.delete_back();
        }
    }

    /// Delete the selection, leaving the cursor at its start.
    /// Returns `true` when something was deleted.
    pub fn delete_selection(&mut self) -> bool {
        let Some(r) = self.selection() else {
            self.anchor = None;
            return false;
        };
        self.chars.drain(r.clone());
        self.cursor = r.start;
        self.anchor = None;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str, cursor: usize) -> EditBuffer {
        let mut b = EditBuffer::from_text(text);
        b.cursor = cursor;
        b
    }

    #[test]
    fn a_fresh_buffer_has_no_selection() {
        assert_eq!(EditBuffer::from_text("abc").selection(), None);
        assert_eq!(EditBuffer::empty().selection(), None);
    }

    #[test]
    fn extend_left_selects_backwards_from_the_cursor() {
        let mut b = at("hello", 5);
        b.extend_left();
        b.extend_left();
        assert_eq!(b.selection(), Some(3..5));
        assert_eq!(b.cursor, 3);
        assert_eq!(b.selected_text().as_deref(), Some("lo"));
    }

    #[test]
    fn extend_right_selects_forwards_and_shrinks_back_to_nothing() {
        let mut b = at("hello", 1);
        b.extend_right();
        b.extend_right();
        assert_eq!(b.selection(), Some(1..3));
        b.extend_left();
        b.extend_left();
        assert_eq!(b.selection(), None, "anchor == cursor is no selection");
    }

    #[test]
    fn extend_home_and_end_stay_on_the_cursors_line() {
        let mut b = at("ab\ncdef", 5);
        b.extend_home();
        assert_eq!(b.selection(), Some(3..5));
        b.clear_selection();
        b.cursor = 4;
        b.extend_end();
        assert_eq!(b.selection(), Some(4..7));
    }

    #[test]
    fn extending_at_the_buffer_edge_does_not_invent_a_selection() {
        let mut b = at("ab", 0);
        b.extend_left();
        assert_eq!(b.selection(), None);
        let mut b = at("ab", 2);
        b.extend_right();
        assert_eq!(b.selection(), None);
    }

    #[test]
    fn plain_movement_clears_the_selection() {
        let mut b = at("hello", 5);
        b.extend_left();
        b.move_left();
        assert_eq!(b.selection(), None);
        assert_eq!(b.cursor, 3, "the cursor moves from where it was");

        b.extend_right();
        b.move_right();
        assert_eq!(b.selection(), None);

        b.extend_right();
        b.move_home();
        assert_eq!(b.selection(), None);

        b.extend_right();
        b.move_end();
        assert_eq!(b.selection(), None);

        b.extend_left();
        b.move_up();
        assert_eq!(b.selection(), None);

        b.extend_left();
        b.move_down();
        assert_eq!(b.selection(), None);
    }

    #[test]
    fn typing_replaces_the_selection() {
        let mut b = at("hello", 5);
        b.extend_left();
        b.extend_left();
        b.insert_char('y');
        assert_eq!(b.as_string(), "hely");
        assert_eq!(b.cursor, 4);
        assert_eq!(b.selection(), None);
    }

    #[test]
    fn insert_pair_and_insert_str_replace_the_selection_too() {
        let mut b = at("abc", 3);
        b.extend_left();
        b.insert_pair('(', ')');
        assert_eq!(b.as_string(), "ab()");
        assert_eq!(b.cursor, 3);

        let mut b = at("abc", 3);
        b.extend_left();
        b.insert_str("XY");
        assert_eq!(b.as_string(), "abXY");
    }

    #[test]
    fn backspace_and_delete_remove_only_the_selection() {
        let mut b = at("hello", 5);
        b.extend_left();
        b.extend_left();
        assert!(b.delete_back());
        assert_eq!(b.as_string(), "hel");

        let mut b = at("hello", 1);
        b.extend_right();
        assert!(b.delete_forward());
        assert_eq!(b.as_string(), "hllo");
        assert_eq!(b.cursor, 1);
    }

    #[test]
    fn delete_word_back_removes_the_selection_not_a_word() {
        let mut b = at("hello world", 11);
        b.extend_left();
        b.delete_word_back();
        assert_eq!(b.as_string(), "hello worl");
    }

    #[test]
    fn a_selection_inside_an_empty_pair_is_not_a_pair_collapse() {
        let mut b = at("[[]]", 2);
        b.extend_left();
        assert!(!b.delete_pair_back());
        assert!(b.delete_back());
        assert_eq!(b.as_string(), "[]]");
    }

    #[test]
    fn wrap_selection_keeps_the_inner_text_selected_in_both_directions() {
        let mut b = at("a🎉b c", 3);
        b.extend_home();
        assert!(b.wrap_selection('*'));
        assert!(b.wrap_selection('*'));
        assert_eq!(b.as_string(), "**a🎉b** c");
        assert_eq!(b.selected_text().as_deref(), Some("a🎉b"));
        assert_eq!(b.cursor, 2, "a backwards selection stays backwards");

        let mut b = at("see docs", 4);
        b.extend_end();
        assert!(b.wrap_selection('['));
        assert_eq!(b.as_string(), "see [docs]");
        assert_eq!(b.cursor, 9);
    }

    #[test]
    fn wrap_selection_declines_other_chars_and_no_selection() {
        let mut b = at("abc", 3);
        assert!(!b.wrap_selection('*'));
        b.extend_left();
        for ch in ['x', '(', '{', ']', ' '] {
            assert!(!b.wrap_selection(ch), "{ch:?}");
        }
        assert_eq!(b.as_string(), "abc");
    }

    #[test]
    fn replace_selection_swaps_the_span_and_parks_the_cursor_after_it() {
        let mut b = at("see docs here", 8);
        for _ in 0..4 {
            b.extend_left();
        }
        assert_eq!(b.selected_text().as_deref(), Some("docs"));
        b.replace_selection("[docs](u)");
        assert_eq!(b.as_string(), "see [docs](u) here");
        assert_eq!(b.cursor, 4 + "[docs](u)".chars().count());
        assert_eq!(b.selection(), None);
    }

    #[test]
    fn replace_selection_without_one_inserts_at_the_cursor() {
        let mut b = at("ab", 1);
        b.replace_selection("XY");
        assert_eq!(b.as_string(), "aXYb");
        assert_eq!(b.cursor, 3);
    }

    #[test]
    fn delete_selection_reports_whether_it_did_anything() {
        let mut b = at("abc", 3);
        assert!(!b.delete_selection());
        b.extend_left();
        assert!(b.delete_selection());
        assert_eq!(b.as_string(), "ab");
    }

    #[test]
    fn split_selection_cuts_the_buffer_in_three() {
        let mut b = at("see docs here", 8);
        for _ in 0..4 {
            b.extend_left();
        }
        assert_eq!(
            b.split_selection(),
            Some(("see ".into(), "docs".into(), " here".into()))
        );
        b.clear_selection();
        assert_eq!(b.split_selection(), None);
    }

    #[test]
    fn selections_count_chars_not_bytes() {
        let mut b = at("a🎉b", 3);
        b.extend_left();
        b.extend_left();
        assert_eq!(b.selection(), Some(1..3));
        assert_eq!(b.selected_text().as_deref(), Some("🎉b"));
        b.insert_char('x');
        assert_eq!(b.as_string(), "ax");
    }

    #[test]
    fn a_stale_anchor_past_the_end_is_no_selection() {
        let mut b = at("abcd", 4);
        b.extend_left();
        b.chars.truncate(2);
        b.cursor = 2;
        assert_eq!(b.selection(), None);
        b.insert_char('z');
        assert_eq!(b.as_string(), "abz");
    }
}
