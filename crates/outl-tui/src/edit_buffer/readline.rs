//! Word motions and kills for [`EditBuffer`]: the readline set an
//! overlay query field answers through `input::line_edit`.
//!
//! A word is a whitespace-bounded run. [`word_left`] / [`word_right`]
//! are the one definition: Normal mode's `w` / `b` in
//! `actions::nav::cursor` call them too, so a word means one thing in
//! every surface of this client.
//!
//! The kills are line-local through [`outl_md::view`]'s line math, like
//! `move_home` / `move_end`: one owner of `(line, col) ↔ char_idx`, so
//! Insert mode can adopt them later without a second definition of
//! "line". Like every edit op, a live selection is deleted first and
//! is the whole effect.

use super::EditBuffer;

/// The start of the word before char offset `i` in `chars`: back over
/// whitespace, then over the word. `i` past the end counts as the end.
pub(crate) fn word_left(chars: &[char], i: usize) -> usize {
    let mut i = i.min(chars.len());
    while i > 0 && chars[i - 1].is_whitespace() {
        i -= 1;
    }
    while i > 0 && !chars[i - 1].is_whitespace() {
        i -= 1;
    }
    i
}

/// The start of the next word after char offset `i`: past the rest of
/// this one, then past the whitespace after it.
pub(crate) fn word_right(chars: &[char], i: usize) -> usize {
    let len = chars.len();
    let mut i = i.min(len);
    while i < len && !chars[i].is_whitespace() {
        i += 1;
    }
    while i < len && chars[i].is_whitespace() {
        i += 1;
    }
    i
}

impl EditBuffer {
    /// Move the cursor to the start of the previous word.
    pub fn move_word_left(&mut self) {
        self.anchor = None;
        self.cursor = word_left(&self.chars, self.cursor);
    }

    /// Move the cursor to the start of the next word (past the rest of
    /// this one, then past the whitespace after it).
    pub fn move_word_right(&mut self) {
        self.anchor = None;
        self.cursor = word_right(&self.chars, self.cursor);
    }

    /// Delete from the cursor to the start of the current word.
    pub fn delete_word_back(&mut self) {
        if self.delete_selection() {
            return;
        }
        let start = self.cursor;
        self.move_word_left();
        self.chars.drain(self.cursor..start);
    }

    /// Delete from the start of the cursor's line to the cursor
    /// (`Ctrl+U`).
    pub fn kill_to_line_start(&mut self) {
        if self.delete_selection() {
            return;
        }
        let end = self.cursor.min(self.chars.len());
        let text = self.as_string();
        let (line, _) = outl_md::view::char_to_line_col(&text, end);
        let start = outl_md::view::line_col_to_char(&text, line, 0);
        self.chars.drain(start..end);
        self.cursor = start;
    }

    /// Delete from the cursor to the end of the cursor's line
    /// (`Ctrl+K`). The newline that ends the line stays.
    pub fn kill_to_line_end(&mut self) {
        if self.delete_selection() {
            return;
        }
        let start = self.cursor.min(self.chars.len());
        let text = self.as_string();
        let (line, _) = outl_md::view::char_to_line_col(&text, start);
        // `usize::MAX` asks for the line's end; see `move_end`.
        let end = outl_md::view::line_col_to_char(&text, line, usize::MAX);
        self.chars.drain(start..end);
        self.cursor = start;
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
    fn move_word_left_with_cursor_past_end_does_not_panic() {
        let mut b = at("alpha beta gamma delta epsil", 70);
        b.move_word_left();
        assert_eq!(b.cursor, 23);
    }

    #[test]
    fn move_word_boundaries() {
        let mut b = EditBuffer::from_text("hello world today");
        b.move_word_left();
        assert_eq!(b.cursor, 12); // start of "today"
        b.move_word_left();
        assert_eq!(b.cursor, 6); // start of "world"
        b.move_word_left();
        assert_eq!(b.cursor, 0); // start of "hello"
    }

    #[test]
    fn move_word_right_lands_on_the_next_word_start() {
        let mut b = at("hello  world today", 0);
        b.move_word_right();
        assert_eq!(b.cursor, 7, "past `hello` and both spaces");
        b.move_word_right();
        assert_eq!(b.cursor, 13);
        b.move_word_right();
        assert_eq!(b.cursor, 18, "the last word ends at the buffer's end");
        b.move_word_right();
        assert_eq!(b.cursor, 18, "and stays there");
    }

    #[test]
    fn move_word_right_from_mid_word_and_past_the_end() {
        let mut b = at("ab cd", 1);
        b.move_word_right();
        assert_eq!(b.cursor, 3);
        let mut b = at("ab", 9);
        b.move_word_right();
        assert_eq!(
            b.cursor, 2,
            "a cursor past the end clamps instead of panicking"
        );
    }

    #[test]
    fn word_motions_clear_a_selection() {
        let mut b = at("ab cd", 1);
        b.anchor = Some(0);
        b.move_word_right();
        assert_eq!(b.selection(), None);
    }

    #[test]
    fn delete_word_back_removes_word() {
        let mut b = EditBuffer::from_text("hello world");
        b.delete_word_back();
        assert_eq!(b.as_string(), "hello ");
    }

    #[test]
    fn kill_to_line_start_removes_what_is_before_the_cursor() {
        let mut b = at("hello world", 6);
        b.kill_to_line_start();
        assert_eq!(b.as_string(), "world");
        assert_eq!(b.cursor, 0);
    }

    #[test]
    fn kill_to_line_end_removes_what_is_after_the_cursor() {
        let mut b = at("hello world", 5);
        b.kill_to_line_end();
        assert_eq!(b.as_string(), "hello");
        assert_eq!(b.cursor, 5);
    }

    #[test]
    fn both_kills_stay_on_the_cursors_line() {
        // A multi-line buffer: neither kill may reach across the `\n`.
        let mut b = at("one\ntwo three\nfour", 8); // after `two `
        b.kill_to_line_start();
        assert_eq!(b.as_string(), "one\nthree\nfour");
        assert_eq!(b.cursor, 4);

        let mut b = at("one\ntwo three\nfour", 7); // after `two`
        b.kill_to_line_end();
        assert_eq!(b.as_string(), "one\ntwo\nfour");
        assert_eq!(b.cursor, 7);
    }

    #[test]
    fn kills_at_the_line_edge_change_nothing() {
        let mut b = at("abc", 0);
        b.kill_to_line_start();
        assert_eq!(b.as_string(), "abc");
        let mut b = at("abc", 3);
        b.kill_to_line_end();
        assert_eq!(b.as_string(), "abc");
    }

    #[test]
    fn kills_take_the_selection_instead_when_there_is_one() {
        let mut b = at("hello world", 8);
        b.anchor = Some(6);
        b.kill_to_line_start();
        assert_eq!(b.as_string(), "hello rld", "only the selection went");
        assert_eq!(b.cursor, 6);

        let mut b = at("hello world", 6);
        b.anchor = Some(8);
        b.kill_to_line_end();
        assert_eq!(b.as_string(), "hello rld");
    }

    #[test]
    fn kills_count_chars_not_bytes() {
        let mut b = at("café olé", 5);
        b.kill_to_line_start();
        assert_eq!(b.as_string(), "olé");
        let mut b = at("café olé", 4);
        b.kill_to_line_end();
        assert_eq!(b.as_string(), "café");
    }
}
