//! Visual-mode rows and select-all. Same owner as `defaults.rs`,
//! split out because that file sits at its size ceiling.
//!
//! Called right after the table in `default_bindings`, so these rows
//! keep the position they had when they were its last section.

use super::chords::{ch, ctrl, key, meta, shift};
use crate::action::Action;
use crate::binding::{Binding, Mode};
use crate::chord::Key;

pub(super) fn bindings() -> Vec<Binding> {
    use Mode::*;

    vec![
        Binding::new(key(Key::Esc), Visual, Action::ExitInsert, "Leave Visual"),
        Binding::new(ch('y'), Visual, Action::YankRange, "Yank range"),
        // Without these, Visual `Ctrl+C` fell through to the Global
        // `Quit` row and closed the window on Linux / Windows. The TUI
        // is unaffected: its event loop handles `Ctrl+C` before Visual.
        Binding::new(meta('c'), Visual, Action::YankRange, "Copy range (Cmd+C)"),
        Binding::new(ctrl('c'), Visual, Action::YankRange, "Copy range (Ctrl+C)"),
        Binding::new(ch('d'), Visual, Action::DeleteRange, "Delete range"),
        // `Delete` / `Backspace` delete the range too — the vim-free
        // way to erase a multi-selection (a non-vim user never reaches
        // for `d`). The TUI keeps `d` / `x`; these are the desktop's
        // standard-keyboard spellings of the same batch delete.
        Binding::new(
            key(Key::Delete),
            Visual,
            Action::DeleteRange,
            "Delete range (Delete)",
        ),
        Binding::new(
            key(Key::Backspace),
            Visual,
            Action::DeleteRange,
            "Delete range (Backspace)",
        ),
        Binding::new(ch('j'), Visual, Action::SelectionDown, "Extend down"),
        Binding::new(ch('k'), Visual, Action::SelectionUp, "Extend up"),
        // `Shift+↓` / `Shift+↑` keep extending once selection mode is
        // active (the non-vim entry chord stays consistent inside the
        // range).
        Binding::new(
            shift(Key::Down),
            Visual,
            Action::SelectRangeDown,
            "Extend down (Shift+Down)",
        ),
        Binding::new(
            shift(Key::Up),
            Visual,
            Action::SelectRangeUp,
            "Extend up (Shift+Up)",
        ),
        // `Cmd/Ctrl+A` outside a block editor selects every visible
        // block, the way it selects every item in any native list.
        // Normal and Visual only, never Insert: inside a textarea the
        // chord is the OS select-all of the block's text, and a row
        // here would take it away. Dual-spelled because the desktop
        // adapter never rewrites `Cmd`↔`Ctrl`.
        Binding::new(
            meta('a'),
            Normal,
            Action::SelectAllBlocks,
            "Select all blocks",
        ),
        Binding::new(
            ctrl('a'),
            Normal,
            Action::SelectAllBlocks,
            "Select all blocks",
        ),
        Binding::new(
            meta('a'),
            Visual,
            Action::SelectAllBlocks,
            "Select all blocks",
        ),
        Binding::new(
            ctrl('a'),
            Visual,
            Action::SelectAllBlocks,
            "Select all blocks",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use crate::support::{support, Support};
    use crate::{command_name, lookup, Action, Chord, ChordSequence, Key, Mode, Modifiers};

    fn chord(mods: Modifiers, c: char) -> ChordSequence {
        ChordSequence::chord(Chord::new(mods, Key::char(c)))
    }

    #[test]
    fn cmd_and_ctrl_a_select_all_blocks_outside_the_editor() {
        for mods in [Modifiers::META, Modifiers::CTRL] {
            for mode in [Mode::Normal, Mode::Visual] {
                assert_eq!(
                    lookup(mode, &chord(mods, 'a')),
                    Some(Action::SelectAllBlocks),
                    "{mods:?}+A in {mode:?}",
                );
            }
        }
    }

    #[test]
    fn select_all_never_takes_the_chord_from_a_textarea() {
        // In Insert the chord has to reach the textarea, where it is
        // the OS select-all of the block's own text.
        for mods in [Modifiers::META, Modifiers::CTRL] {
            assert_eq!(lookup(Mode::Insert, &chord(mods, 'a')), None);
            assert_eq!(lookup(Mode::Overlay, &chord(mods, 'a')), None);
        }
    }

    #[test]
    fn select_all_blocks_has_a_name_and_a_verdict_per_client() {
        assert_eq!(command_name(Action::SelectAllBlocks), "select-all-blocks");
        let s = support(Action::SelectAllBlocks);
        assert!(matches!(s.desktop, Support::Full));
        // The TUI has no select-all, so the nudge spells the keys
        // that build the same range by hand.
        let Support::Missing(tui) = s.tui else {
            panic!("the TUI has no select-all chord: it is Missing");
        };
        assert!(tui.contains("`V`"), "the nudge has to name Visual: {tui:?}");
        let Support::Missing(mobile) = s.mobile else {
            panic!("mobile has no select-all: it is Missing");
        };
        assert!(
            mobile.contains("Select blocks"),
            "the nudge has to name the long-press row: {mobile:?}"
        );
    }
}
