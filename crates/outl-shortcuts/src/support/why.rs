//! The sentence a client shows when it cannot deliver an
//! [`Action`](crate::Action).
//!
//! Invariant 12: the reason text belongs to the catalog, never to
//! the client — a client that writes its own wording is a second
//! copy of the fact. Split out of `support.rs` only because that
//! file is at its size ceiling; this is still the same owner.
//!
//! A reason repeated across rows is named once here, so a re-wording
//! cannot land on some rows and miss others.

/// The desktop has no character cursor inside a block, so every
/// vim op that addresses a column has nowhere to land.
/// See RFC 0070 and `docs/desktop-keybindings.md` → "Vim parity".
pub const NO_CHAR_CURSOR: &str =
    "This vim op needs a character cursor inside the block, which only the TUI has. \
     Edit the block and use the arrow keys, or run it from the TUI.";

/// Mobile drives the outline by touch; there is no selection to
/// move and no modal Normal state to move it in.
pub const TOUCH_ONLY: &str =
    "Not on mobile — tap the block you want instead of moving a selection.";

/// Mobile has no keyboard chord surface for vim-modal state.
pub const NO_VIM_MODE: &str = "Mobile has no vim modes — it edits directly on tap.";

/// The TUI renders `**bold**` / `_italic_` / `` `code` `` /
/// `~~strike~~` (`outl-tui/src/view/inline.rs`) and has no chord
/// that *writes* the delimiters — `input/insert.rs` binds no
/// wrap key, and nothing under `outl-tui/src` mentions any of
/// the four wrap actions. The catalog said `Full` here on all
/// three clients from the day the rows landed.
pub const NO_TUI_INLINE_WRAP: &str =
    "The TUI has no chord for inline markdown — edit the block and type the markers \
     around the text yourself: `**bold**`, `_italic_`, `` `code` ``, `~~strike~~`.";

/// Same gap; a link needs its own repair text (two delimiters
/// with the caret between them, not one on each side).
pub const NO_TUI_LINK: &str =
    "The TUI has no link chord — edit the block and type `[label](url)`, or `[[page]]` \
     to link another page in the workspace.";

/// `ToolbarAction` in `@outl/shared` is the whole mobile button
/// set and carries `bold` / `italic` / `code` and nothing else
/// from this family; there is no second wrapping surface.
pub const NO_MOBILE_STRIKE: &str =
    "Strikethrough isn't on the mobile toolbar — type `~~` on each side of the text \
     instead (the bold, italic and code buttons are there).";

/// Same list, same absence. The two bracket buttons mobile does
/// ship (`[[`, `((`) insert refs, not a markdown link.
pub const NO_MOBILE_LINK: &str =
    "There's no link button on the mobile toolbar — type `[label](url)` by hand, or use \
     the `[[` button to link another page in the workspace.";

/// A plugin page view is a toggle in the page header on the GUI
/// clients: there is no chord to press, so a chord that resolves
/// there points at the button.
pub const PLUGIN_VIEW_IS_A_BUTTON: &str =
    "The plugin's page view is a button in the page header, not a key — use it to switch \
     between the view and the outline.";

/// The quick capture box is a GUI overlay (desktop global hotkey,
/// mobile sheet). The terminal adds to today the ordinary way.
pub const TUI_NO_CAPTURE: &str =
    "The terminal has no capture box yet; open today's journal and add a block.";

/// Mobile has no selected block to paste after: the system paste
/// lands wherever the caret is, inside the block being edited.
pub const MOBILE_PASTE_AT_CARET: &str =
    "Mobile pastes at the caret, not after a selected block — tap a block, then use the \
     system paste.";

/// `export_markdown` is wired to the GUI clients only.
pub const TUI_NO_EXPORT: &str =
    "Export isn't in the terminal yet; the workspace `.md` files are already plain Markdown.";

/// The guided import is a desktop dialog; the terminal has a command.
pub const TUI_NO_IMPORT: &str =
    "Import runs from the terminal as `outl import`; the TUI has no import flow.";

/// Importing a large graph wants a keyboard, a file picker and time.
pub const MOBILE_NO_IMPORT: &str =
    "Import is desktop-only for now; import on a computer and sync the workspace.";

/// Mobile has no chords, so opening a backlink's page at its context is
/// the tap on the breadcrumb line above the row, not a key.
pub const TAP_BREADCRUMB: &str =
    "Tap the breadcrumb above the backlink row to open its page at that block.";

/// Mobile has no chords, so listing the blocks that cite a block is the
/// tap on the count at the end of the block, not a key.
pub const TAP_REF_COUNT: &str = "Tap the count at the end of the block to see what references it.";

/// Find in page ships in the TUI and on the desktop (issue #450), not on
/// the phone yet. Its Search tab is the block search, across every page.
pub const MOBILE_NO_FIND_IN_PAGE: &str =
    "Find in page isn't on mobile yet — the Search tab finds blocks by their text, across \
     every page.";

/// The TUI has no select-all chord, and its Visual mode extends with
/// `j` / `k` only (no `G` arm in `input/visual.rs`), so the nudge
/// spells the keys that build the same range by hand.
pub const TUI_NO_SELECT_ALL: &str =
    "The TUI has no select-all for blocks. Press `g g` to reach the first block, `V` to start \
     a range, then `j` until the last block is in it.";

/// Mobile grows a range by touch (`lib/block-selection.ts`) and has
/// no gesture that takes the whole page at once.
pub const MOBILE_NO_SELECT_ALL: &str =
    "Mobile has no select-all for blocks. Long-press the first block, choose \"Select blocks\", \
     then tap the last block to take everything between them.";

/// The graph view is a desktop canvas; the terminal has no way to
/// draw one, so the nudge points at the client that has it.
pub const TUI_NO_GRAPH: &str =
    "The graph view isn't in the terminal yet — open the desktop app to see how your pages \
     link together.";

/// Same view, not on the phone yet. Backlinks are the per-page answer
/// to "what links here" that mobile does have.
pub const MOBILE_NO_GRAPH: &str =
    "The graph view isn't on mobile yet — open the desktop app to see it, or check a page's \
     backlinks to see what links to it.";

/// The terminal's `Ctrl+B` hides the whole backlinks panel and the
/// choice is not remembered, so it shares the chord's name with the
/// desktop's fold but not its meaning: `Partial`, not `Full`.
pub const TUI_HIDES_BACKLINKS: &str =
    "The terminal hides the whole backlinks panel with `Ctrl+B` instead of folding it under its header, and it shows again the next time you open outl. A fold made in the desktop app does not hide the panel here.";

/// Mobile has no handler for `ToggleBacklinks`; its Backlinks section
/// is always drawn below the page.
pub const MOBILE_NO_BACKLINKS_FOLD: &str =
    "Backlinks can't be folded on the phone yet, so they always show below the page, even when you folded them in the desktop app. Scroll past them to reach nested pages.";

/// Mobile shows one pane at a time, so there is no sidebar to toggle.
pub const MOBILE_SINGLE_PANE: &str =
    "Mobile is single-pane — the page switcher replaces the sidebar.";

/// Mobile has no chord surface; the section header is the control.
pub const MOBILE_TAP_UNLINKED_HEADER: &str =
    "The phone has no key for this: tap the Unlinked references header below the page.";

#[cfg(test)]
mod tests {
    use crate::{support, Action, Client, Support};

    /// The graph is a desktop canvas; the terminal and the phone say
    /// so in their own sentence, and the desktop performs both views.
    #[test]
    fn the_graph_views_are_desktop_only_with_a_sentence_elsewhere() {
        for action in [Action::OpenGraphView, Action::OpenLocalGraph] {
            let s = support(action);
            assert_eq!(s.get(Client::Desktop), Support::Full, "{action:?}");
            assert_eq!(s.get(Client::Tui), Support::Missing(super::TUI_NO_GRAPH));
            assert_eq!(
                s.get(Client::Mobile),
                Support::Missing(super::MOBILE_NO_GRAPH)
            );
        }
    }
}
