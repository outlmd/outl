//! The caret inside the selected block's text.
//!
//! Character granularity — moving between blocks is
//! `super::selection`. Every reader here honours `App::focus`, so a
//! backlink block reports its own text rather than the outline's.

use crate::outline_ops::{node_at_path, path_for_index};
use crate::state::{App, Focus};

impl App {
    /// Current selected block's text (or empty if no selection).
    /// Honours `app.focus` so backlink blocks return their own text.
    pub(crate) fn current_block_text(&self) -> String {
        match &self.focus {
            Focus::Outline => {
                let Some(path) = path_for_index(&self.page.blocks, self.selected) else {
                    return String::new();
                };
                node_at_path(&self.page.blocks, &path)
                    .map(|n| n.text.clone())
                    .unwrap_or_default()
            }
            Focus::Backlink { idx, node } => {
                let backlinks = self.backlinks_for_current();
                // The citing block, or the descendant `node` names in
                // its subtree; a stale `idx` names nothing at all.
                backlinks
                    .get(*idx)
                    .map(|bl| self.backlink_text_of(bl, *node))
                    .unwrap_or_default()
            }
        }
    }

    pub(crate) fn current_block_char_count(&self) -> usize {
        self.current_block_text().chars().count()
    }

    pub(crate) fn move_cursor_col(&mut self, delta: i32) {
        let max = self.current_block_char_count() as i32;
        let next = (self.cursor_col as i32 + delta).clamp(0, max);
        self.cursor_col = next as usize;
    }

    /// Pull a column left past the end of the line back onto it.
    ///
    /// The column outlives the text it indexes: an edit, a peer reload
    /// or an external change can shorten the block while `cursor_col`
    /// keeps its old value. Writers call this after replacing text;
    /// readers that index still clamp, so a missed writer cannot panic.
    pub(crate) fn clamp_cursor_col(&mut self) {
        self.cursor_col = self.cursor_col.min(self.current_block_char_count());
    }

    pub(crate) fn cursor_to_home(&mut self) {
        self.cursor_col = 0;
    }

    pub(crate) fn cursor_to_end(&mut self) {
        self.cursor_col = self.current_block_char_count();
    }

    pub(crate) fn cursor_word_left(&mut self) {
        let text = self.current_block_text();
        let chars: Vec<char> = text.chars().collect();
        let mut i = self.cursor_col.min(chars.len());
        while i > 0 && chars[i - 1].is_whitespace() {
            i -= 1;
        }
        while i > 0 && !chars[i - 1].is_whitespace() {
            i -= 1;
        }
        self.cursor_col = i;
    }

    pub(crate) fn cursor_word_right(&mut self) {
        let text = self.current_block_text();
        let chars: Vec<char> = text.chars().collect();
        let len = chars.len();
        let mut i = self.cursor_col.min(len);
        while i < len && !chars[i].is_whitespace() {
            i += 1;
        }
        while i < len && chars[i].is_whitespace() {
            i += 1;
        }
        self.cursor_col = i;
    }
}

#[cfg(test)]
mod tests {
    use crate::actions::page_test_support::{fresh_app, press, seed};
    use crate::edit_buffer::EditBuffer;
    use crate::state::{App, Mode};
    use outl_md::parse::OutlineNode;

    /// Exactly 28 chars, 28 bytes.
    const LINE: &str = "alpha beta gamma delta epsil";

    /// An app whose only block holds `text`, with the caret column
    /// forced to `col` the way a shrink leaves it.
    fn app_with(text: &str, col: usize) -> (App, tempfile::TempDir) {
        let (mut app, dir) = fresh_app();
        app.page.blocks = vec![OutlineNode {
            text: text.to_string(),
            children: vec![],
            properties: vec![],
        }];
        app.flat_len = 1;
        app.selected = 0;
        app.cursor_col = col;
        (app, dir)
    }

    #[test]
    fn stale_column_past_a_shorter_block_does_not_panic_word_left() {
        assert_eq!(LINE.chars().count(), 28);
        let (mut app, _dir) = app_with(LINE, 70);
        press(&mut app, 'b');
        assert_eq!(app.cursor_col, 23, "lands on the start of the last word");
    }

    #[test]
    fn stale_column_does_not_panic_any_char_motion() {
        for keys in ["w", "e", "fx", "Fa", "x", "X", "D", "rz", "~", "h", "l"] {
            let (mut app, _dir) = app_with(LINE, 70);
            for c in keys.chars() {
                press(&mut app, c);
            }
            // A failed `f`/`F` search leaves the column alone, so the
            // bound is asserted after a word motion has read it.
            press(&mut app, 'b');
            assert!(
                app.cursor_col <= 28,
                "`{keys}` then `b` left the column at {}",
                app.cursor_col
            );
        }
    }

    #[test]
    fn stale_column_word_right_lands_at_end_of_line() {
        let (mut app, _dir) = app_with(LINE, 70);
        app.cursor_word_right();
        assert_eq!(app.cursor_col, 28);
    }

    /// 14 four-byte code points plus 14 ASCII: 28 chars, 70 bytes.
    /// A byte length used as a char column is the other way to land
    /// past the end.
    #[test]
    fn a_byte_length_used_as_a_column_does_not_panic() {
        let text = format!("{}{}", "\u{1F600}".repeat(14), "abcdefghijklmn");
        assert_eq!(text.chars().count(), 28);
        assert_eq!(text.len(), 70);
        for key in ['b', 'w'] {
            let (mut app, _dir) = app_with(&text, text.len());
            press(&mut app, key);
            assert!(app.cursor_col <= 28, "`{key}` left {}", app.cursor_col);
        }
    }

    #[test]
    fn stale_column_on_an_empty_line_goes_to_zero() {
        for key in ['b', 'w'] {
            let (mut app, _dir) = app_with("", 70);
            press(&mut app, key);
            assert_eq!(app.cursor_col, 0, "`{key}` on an empty line");
        }
    }

    #[test]
    fn clamp_cursor_col_only_pulls_a_column_that_is_past_the_end() {
        let (mut app, _dir) = app_with(LINE, 70);
        app.clamp_cursor_col();
        assert_eq!(app.cursor_col, 28);
        app.cursor_col = 5;
        app.clamp_cursor_col();
        assert_eq!(app.cursor_col, 5);
    }

    /// `$`, `i`, delete text, `Esc` used to leave the Normal column
    /// past the shorter line.
    #[test]
    fn committing_a_shorter_edit_keeps_the_column_inside_the_line() {
        let long = "x".repeat(70);
        let (mut app, _dir) = app_with(&long, 0);
        press(&mut app, '$');
        assert_eq!(app.cursor_col, 70);
        press(&mut app, 'i');
        let Mode::Insert { buffer, .. } = &mut app.mode else {
            panic!("`i` must enter Insert");
        };
        *buffer = EditBuffer::from_text(LINE);
        app.commit_insert();
        assert_eq!(app.cursor_col, 28);
        press(&mut app, 'b');
        assert!(app.cursor_col <= 28);
    }

    #[test]
    fn loading_a_shorter_page_keeps_the_column_inside_the_line() {
        let (mut app, _dir) = fresh_app();
        seed(&mut app);
        app.selected = 0;
        app.cursor_col = 70;
        app.load_current();
        assert_eq!(app.current_block_text(), "one");
        assert_eq!(app.cursor_col, 3);
    }
}
