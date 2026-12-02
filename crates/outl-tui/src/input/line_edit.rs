//! One line editor for every overlay query field.
//!
//! The quick switcher, search, the `:` line, the `/` menu and the
//! template picker all keep their query in an [`EditBuffer`], and all
//! of them map a keystroke onto it here. Five copies of
//! "`Backspace` pops, `Char` pushes" were how the fields ended up
//! append-only, with no caret and no way to fix a typo mid-word.
//!
//! The readline set is the mapping, minus the chords the event loop
//! takes first (`Ctrl+C` / `Ctrl+S` / `Ctrl+L`). Anything not listed
//! is [`LineKey::Unhandled`] and **inserts nothing**: a chord this
//! function does not know must reach the overlay's own arms, never the
//! query as a letter (#429).

use super::is_typed_text;
use crate::edit_buffer::EditBuffer;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// What a keystroke did to a query field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineKey {
    /// The text changed: the caller re-filters.
    Edited,
    /// A key this editor owns that left the text as it was (a caret
    /// move, or a delete with nothing to delete). The caller must not
    /// re-filter, because a re-filter is the expensive half
    /// (`refresh_search` scores the whole block index).
    Moved,
    /// Not a line-editing key; the overlay's own arms decide.
    Unhandled,
}

/// Apply `key` to `buf` as a single-line editor.
pub(crate) fn apply_line_key(buf: &mut EditBuffer, key: KeyEvent) -> LineKey {
    let mods = key.modifiers;
    let word = mods.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
    let before = buf.chars.clone();
    match key.code {
        KeyCode::Char(c) if is_typed_text(mods) => buf.insert_char(c),
        KeyCode::Char(c) if mods == KeyModifiers::CONTROL => match c {
            'h' => {
                buf.delete_back();
            }
            'w' => buf.delete_word_back(),
            'u' => buf.kill_to_line_start(),
            'k' => buf.kill_to_line_end(),
            'b' => buf.move_left(),
            'f' => buf.move_right(),
            'a' => buf.move_home(),
            'e' => buf.move_end(),
            _ => return LineKey::Unhandled,
        },
        KeyCode::Char('b') if mods == KeyModifiers::ALT => buf.move_word_left(),
        KeyCode::Char('f') if mods == KeyModifiers::ALT => buf.move_word_right(),
        KeyCode::Backspace if word => buf.delete_word_back(),
        KeyCode::Backspace => {
            buf.delete_back();
        }
        KeyCode::Delete => {
            buf.delete_forward();
        }
        KeyCode::Left if word => buf.move_word_left(),
        KeyCode::Left => buf.move_left(),
        KeyCode::Right if word => buf.move_word_right(),
        KeyCode::Right => buf.move_right(),
        KeyCode::Home => buf.move_home(),
        KeyCode::End => buf.move_end(),
        _ => return LineKey::Unhandled,
    }
    if buf.chars == before {
        LineKey::Moved
    } else {
        LineKey::Edited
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

    fn key(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, mods)
    }

    fn ctrl(c: char) -> KeyEvent {
        key(KeyCode::Char(c), KeyModifiers::CONTROL)
    }

    fn alt(c: char) -> KeyEvent {
        key(KeyCode::Char(c), KeyModifiers::ALT)
    }

    fn plain(code: KeyCode) -> KeyEvent {
        key(code, KeyModifiers::NONE)
    }

    /// Apply one key and return `(text, cursor, outcome)`.
    fn run(text: &str, cursor: usize, k: KeyEvent) -> (String, usize, LineKey) {
        let mut b = at(text, cursor);
        let out = apply_line_key(&mut b, k);
        (b.as_string(), b.cursor, out)
    }

    #[test]
    fn a_typed_char_lands_at_the_caret() {
        assert_eq!(
            run("ac", 1, plain(KeyCode::Char('b'))),
            ("abc".into(), 2, LineKey::Edited)
        );
        assert_eq!(
            run("a", 1, key(KeyCode::Char('B'), KeyModifiers::SHIFT)),
            ("aB".into(), 2, LineKey::Edited)
        );
    }

    #[test]
    fn backspace_and_ctrl_h_delete_back() {
        assert_eq!(
            run("abc", 2, plain(KeyCode::Backspace)),
            ("ac".into(), 1, LineKey::Edited)
        );
        assert_eq!(run("abc", 2, ctrl('h')), ("ac".into(), 1, LineKey::Edited));
    }

    #[test]
    fn backspace_at_column_zero_is_a_move_not_an_edit() {
        // An Edited here would re-run the whole search for nothing.
        assert_eq!(
            run("abc", 0, plain(KeyCode::Backspace)),
            ("abc".into(), 0, LineKey::Moved)
        );
    }

    #[test]
    fn the_word_deletes() {
        let want = ("foo ".to_string(), 4, LineKey::Edited);
        assert_eq!(run("foo bar", 7, ctrl('w')), want);
        assert_eq!(
            run("foo bar", 7, key(KeyCode::Backspace, KeyModifiers::CONTROL)),
            want
        );
        assert_eq!(
            run("foo bar", 7, key(KeyCode::Backspace, KeyModifiers::ALT)),
            want
        );
    }

    #[test]
    fn delete_removes_the_char_under_the_caret() {
        assert_eq!(
            run("abc", 1, plain(KeyCode::Delete)),
            ("ac".into(), 1, LineKey::Edited)
        );
        assert_eq!(
            run("abc", 3, plain(KeyCode::Delete)),
            ("abc".into(), 3, LineKey::Moved)
        );
    }

    #[test]
    fn left_and_right_by_char() {
        for k in [plain(KeyCode::Left), ctrl('b')] {
            assert_eq!(run("abc", 2, k), ("abc".into(), 1, LineKey::Moved));
        }
        for k in [plain(KeyCode::Right), ctrl('f')] {
            assert_eq!(run("abc", 1, k), ("abc".into(), 2, LineKey::Moved));
        }
    }

    #[test]
    fn left_and_right_by_word() {
        for k in [key(KeyCode::Left, KeyModifiers::CONTROL), alt('b')] {
            assert_eq!(run("foo bar", 7, k), ("foo bar".into(), 4, LineKey::Moved));
        }
        for k in [key(KeyCode::Right, KeyModifiers::CONTROL), alt('f')] {
            assert_eq!(run("foo bar", 0, k), ("foo bar".into(), 4, LineKey::Moved));
        }
    }

    #[test]
    fn home_and_end() {
        for k in [plain(KeyCode::Home), ctrl('a')] {
            assert_eq!(run("abc", 2, k), ("abc".into(), 0, LineKey::Moved));
        }
        for k in [plain(KeyCode::End), ctrl('e')] {
            assert_eq!(run("abc", 1, k), ("abc".into(), 3, LineKey::Moved));
        }
    }

    #[test]
    fn the_two_kills() {
        assert_eq!(
            run("foo bar", 4, ctrl('u')),
            ("bar".into(), 0, LineKey::Edited)
        );
        assert_eq!(
            run("foo bar", 3, ctrl('k')),
            ("foo".into(), 3, LineKey::Edited)
        );
    }

    #[test]
    fn overlay_keys_are_left_to_the_overlay() {
        for code in [
            KeyCode::Up,
            KeyCode::Down,
            KeyCode::Enter,
            KeyCode::Esc,
            KeyCode::Tab,
            KeyCode::BackTab,
        ] {
            assert_eq!(
                run("abc", 1, plain(code)),
                ("abc".into(), 1, LineKey::Unhandled),
                "{code:?} belongs to the overlay"
            );
        }
    }

    #[test]
    fn an_unknown_chord_inserts_nothing() {
        // The #429 guarantee: a chord this editor does not know is
        // never typed into the query as a letter.
        for k in [
            ctrl('p'),
            ctrl('j'),
            alt('x'),
            key(
                KeyCode::Char('w'),
                KeyModifiers::CONTROL | KeyModifiers::ALT,
            ),
            key(KeyCode::Char('a'), KeyModifiers::SUPER),
        ] {
            assert_eq!(
                run("abc", 1, k),
                ("abc".into(), 1, LineKey::Unhandled),
                "{k:?}"
            );
        }
    }
}
