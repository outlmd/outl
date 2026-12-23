//! Sidebar, backlinks, incoming block refs and plugin page view toggles. Same owner as `defaults.rs`, split out
//! only because that file sits at its size ceiling.

use super::chords::{key, pair, shift, shift_ctrl_ch, shift_meta_ch};
use crate::action::Action;
use crate::binding::{Binding, Mode};
use crate::Key;

/// `Cmd/Ctrl+Shift+E` toggles the sidebar and `Cmd/Ctrl+Shift+B` folds
/// the Backlinks section. Spelled for both OSes because the desktop
/// adapter never rewrites `Cmd` to `Ctrl`: with only the `META` row,
/// the chord never fired on Linux or Windows.
pub(super) fn bindings() -> Vec<Binding> {
    let sidebar = "Toggle sidebar";
    let backlinks = "Fold or unfold backlinks";
    let region_focus = "Cycle keyboard focus between visible regions";
    vec![
        Binding::new(
            shift_meta_ch('e'),
            Mode::Global,
            Action::ToggleSidebar,
            sidebar,
        ),
        Binding::new(
            shift_ctrl_ch('e'),
            Mode::Global,
            Action::ToggleSidebar,
            sidebar,
        ),
        Binding::new(
            key(Key::Function(6)),
            Mode::Normal,
            Action::CycleRegionFocus,
            region_focus,
        ),
        Binding::new(
            shift(Key::Function(6)),
            Mode::Normal,
            Action::CycleRegionFocus,
            region_focus,
        ),
        Binding::new(
            shift_meta_ch('b'),
            Mode::Global,
            Action::ToggleBacklinks,
            backlinks,
        ),
        Binding::new(
            shift_ctrl_ch('b'),
            Mode::Global,
            Action::ToggleBacklinks,
            backlinks,
        ),
        // `g w` ("go window"): the TUI's switch between a plugin's page
        // view and the outline. The GUI clients use a header button,
        // which `support()` records.
        Binding::new(
            pair('g', 'w'),
            Mode::Normal,
            Action::TogglePluginPageView,
            "Toggle the plugin's page view (chord)",
        ),
        // `g b`: list the blocks that cite the selected block.
        Binding::new(
            pair('g', 'b'),
            Mode::Normal,
            Action::OpenBlockRefs,
            "List the blocks that reference this block (chord)",
        ),
        // `g u` ("go unlinked"): open or close Unlinked references.
        Binding::new(
            pair('g', 'u'),
            Mode::Normal,
            Action::ToggleUnlinkedReferences,
            "Show or hide unlinked references (chord)",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use crate::action::Action;
    use crate::binding::Mode;
    use crate::{default_bindings, lookup, Chord, ChordSequence, Key, Modifiers};

    fn global(mods: Modifiers, c: char) -> Option<Action> {
        let seq = ChordSequence::chord(Chord::new(mods, Key::char(c)));
        lookup(Mode::Global, &seq)
    }

    #[test]
    fn panel_toggles_have_a_chord_on_both_oses() {
        let meta = Modifiers::SHIFT | Modifiers::META;
        let ctrl = Modifiers::SHIFT | Modifiers::CTRL;
        for (c, action) in [('b', Action::ToggleBacklinks), ('e', Action::ToggleSidebar)] {
            assert_eq!(global(meta, c), Some(action), "META+Shift+{c}");
            assert_eq!(global(ctrl, c), Some(action), "Ctrl+Shift+{c}");
        }
    }

    #[test]
    fn the_backlinks_chord_is_labelled_as_a_fold_or_unfold() {
        let rows: Vec<_> = default_bindings()
            .into_iter()
            .filter(|b| b.action == Action::ToggleBacklinks)
            .collect();
        assert_eq!(rows.len(), 2);
        for row in rows {
            assert_eq!(row.description, "Fold or unfold backlinks");
        }
    }
}
