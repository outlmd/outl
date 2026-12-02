//! Find-in-page row. Same owner as `defaults.rs`, split out only
//! because that file sits at its size ceiling.

use super::chords::{ch, ctrl, meta};
use crate::action::Action;
use crate::binding::{Binding, Mode};

/// `Cmd+F` finds text in the open page, the chord every editor and
/// browser uses. `Global`, so it fires from inside a block too.
///
/// `Ctrl+F` is the same chord on Linux and Windows, and the terminal's
/// spelling. It is `Global` as well: on Windows WebView2 answers a
/// `Ctrl+F` nobody `preventDefault`s with its own find box, so a
/// `Normal`-only row opened the browser's search from inside a block
/// and ours from outside it. The price is macOS forward-char inside a
/// desktop textarea, the same one `Ctrl+P` already pays for the quick
/// switcher. The TUI's own arm in `input/normal.rs` answers it in
/// Normal; its Insert keys are its own and do not consult this row.
///
/// `/` is vim's search key, so in Normal it finds in the page too. In
/// Normal only: inside a block a `/` at the start of a word is the
/// inline slash menu on every client, and a plain char in Insert is
/// text. The TUI's `/` overlay moved to `\` (TUI-only, see
/// `tests/tui_only_chords.rs`).
pub(super) fn bindings() -> Vec<Binding> {
    vec![
        Binding::new(meta('f'), Mode::Global, Action::FindInPage, "Find in page"),
        Binding::new(ctrl('f'), Mode::Global, Action::FindInPage, "Find in page"),
        Binding::new(ch('/'), Mode::Normal, Action::FindInPage, "Find in page"),
    ]
}

#[cfg(test)]
mod tests {
    use crate::action::Action;
    use crate::binding::Mode;
    use crate::support::{support, Support};
    use crate::{command_name, lookup, Chord, ChordSequence, Key, Modifiers};

    fn cmd(c: char) -> ChordSequence {
        ChordSequence::chord(Chord::new(Modifiers::META, Key::char(c)))
    }

    #[test]
    fn cmd_f_finds_in_page_from_every_mode() {
        for mode in [Mode::Normal, Mode::Insert, Mode::Visual] {
            assert_eq!(
                lookup(mode, &cmd('f')),
                Some(Action::FindInPage),
                "{mode:?}"
            );
        }
    }

    /// From inside a block too, or WebView2 opens its own find box on
    /// Windows.
    #[test]
    fn ctrl_f_finds_in_page_from_every_mode() {
        let ctrl_f = ChordSequence::chord(Chord::new(Modifiers::CTRL, Key::char('f')));
        for mode in [Mode::Normal, Mode::Insert, Mode::Visual] {
            assert_eq!(lookup(mode, &ctrl_f), Some(Action::FindInPage), "{mode:?}");
        }
    }

    /// Vim's search key, in Normal only: in Insert a `/` is text (and
    /// the inline slash menu at a word start), never a lookup.
    #[test]
    fn slash_finds_in_page_from_normal_only() {
        let slash = ChordSequence::chord(Chord::new(Modifiers::NONE, Key::char('/')));
        assert_eq!(lookup(Mode::Normal, &slash), Some(Action::FindInPage));
        for mode in [Mode::Insert, Mode::Visual, Mode::Overlay] {
            assert_eq!(lookup(mode, &slash), None, "{mode:?}");
        }
    }

    #[test]
    fn cmd_shift_f_is_still_focus_mode() {
        let cmd_shift_f = ChordSequence::chord(Chord::new(
            Modifiers::META | Modifiers::SHIFT,
            Key::char('f'),
        ));
        assert_eq!(
            lookup(Mode::Normal, &cmd_shift_f),
            Some(Action::ToggleFocusMode)
        );
    }

    /// `find` is already the TUI's alias for workspace `/search`, so
    /// the catalog name has to say which find it is.
    #[test]
    fn the_command_is_not_the_search_alias() {
        assert_eq!(command_name(Action::FindInPage), "find-in-page");
    }

    /// The TUI and the desktop ship it; the phone points at its Search
    /// tab instead of swallowing the chord.
    #[test]
    fn the_phone_is_the_one_client_without_find_in_page() {
        let s = support(Action::FindInPage);
        assert_eq!(s.tui, Support::Full);
        assert_eq!(s.desktop, Support::Full);
        assert!(matches!(s.mobile, Support::Missing(_)));
    }
}
