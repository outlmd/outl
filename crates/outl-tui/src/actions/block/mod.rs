//! Block-level mutations: Insert mode, create / indent / outdent /
//! delete / reorder blocks, TODO prefix cycle.
//!
//! All ops snapshot through [`crate::state::App::snapshot_for_undo`]
//! so the history stack can roll back any structural change. Saves
//! go through `App::save` in `lifecycle::persistence`.
//!
//! ## Module layout
//!
//! | Submodule       | What's in it                                                |
//! |-----------------|-------------------------------------------------------------|
//! | `insert`          | `enter_insert`, `commit_insert`, `abort_insert`              |
//! | `structural`      | create / indent / outdent / delete                           |
//! | `move_block`      | move a block among its siblings, and the id/fold bookkeeping |
//! | `backlink_commit` | the one place a cross-page mutation is committed              |
//! | `backlink_gesture`| which gesture is committing: does its op read the logged text, and were keystrokes consumed |
//! | `backlink_target` | which page + block a chord in the backlinks panel acts on    |
//! | `metadata`        | property writes, `toggle_pinned`, `toggle_todo`, `mark_done` |
//! | `mod.rs` (here)   | TODO-prefix cycle helpers shared with `input::insert`        |
//!
//! `backlink_edit` used to sit between the last two: it rendered a
//! source page's whole `.md` and let `reconcile_md` infer which ops
//! that implied. Every one of its callers is a `NodeId`-keyed op
//! through `backlink_commit` now, so no client in this crate writes
//! another page's `.md` to edit a block in it (root invariant 1).

use crate::edit_buffer::EditBuffer;

#[cfg(test)]
mod backlink_children_tests;
mod backlink_commit;
pub(crate) mod backlink_gesture;
#[cfg(test)]
mod backlink_panel_memo_tests;
#[cfg(test)]
mod backlink_stale_tests;
pub(crate) mod backlink_target;
pub(crate) mod insert;
mod metadata;
mod move_block;
mod structural;
mod template;
#[cfg(test)]
pub(crate) mod test_support;

pub(crate) use insert::InsertCursor;

/// Cycle a block's task prefix: none → `TODO ` → `DOING ` → `DONE `
/// → none.
///
/// Delegates to [`outl_actions::cycle_todo`] so the TUI and the
/// mobile client share the exact same rule for cycling state.
pub(crate) fn cycle_todo_state(text: &str) -> String {
    outl_actions::cycle_todo(text)
}

/// Land a block on `DONE ` outright, whatever state it was in.
///
/// A "finish this" gesture means *arrived*, not *one step closer* —
/// cycling is wrong here: on a block carrying a rule but no marker
/// (`remind:: 3pm` needs no task prefix) one cycle would arm `TODO `
/// instead of settling the task, which is the bug [`outl_actions::set_todo`]
/// exists to prevent. Same delegation as [`cycle_todo_state`] so the
/// TUI and the mobile client share one rule for what DONE means.
pub(crate) fn done_todo_state(text: &str) -> String {
    outl_actions::set_todo(text, Some(outl_actions::TodoState::Done))
}

/// Cycle the task prefix directly on an [`EditBuffer`], preserving the
/// cursor's *visual* position relative to the user's text.
///
/// The cursor moves by the **difference between the two prefixes**,
/// never by a constant: `DOING ` is six characters and its neighbours
/// are five, so `TODO ` → `DOING ` shifts the caret right by one and
/// `DOING ` → `DONE ` shifts it back left by one. The earlier version
/// assumed every marker was five characters wide and would have left
/// the caret one column inside the word.
///
/// The whole cycle decision (including quote normalisation) is
/// [`outl_actions::cycle_todo`]'s — this only re-derives where the
/// caret should land.
pub(crate) fn cycle_todo_inline(buffer: &mut EditBuffer) {
    let current: String = buffer.chars.iter().collect();
    let next = outl_actions::cycle_todo(&current);

    // Everything `cycle_todo` rewrites lives in front of the body —
    // including the quote normalisation that turns a legacy `"> TODO x"`
    // into `"TODO > x"` — so the body is a common suffix of both
    // strings. Measuring the task prefix alone read `"> DOING foo"` as
    // unmarked (the quote comes first), so the caret jumped to the end
    // of the line instead of following its character.
    //
    // The split matters for where the caret sits:
    // - a caret in the body follows its character, shifting by the
    //   front-width delta;
    // - a caret at or inside the rewritten front stays at its column
    //   (clamped into the new front). Shifting it by the delta pushed a
    //   column-0 caret one step into the marker, so the next keystroke
    //   landed inside `DOING`.
    let next_chars: Vec<char> = next.chars().collect();
    let common_suffix = buffer
        .chars
        .iter()
        .rev()
        .zip(next_chars.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let old_front = buffer.chars.len() - common_suffix;
    let new_front = next_chars.len() - common_suffix;

    buffer.chars = next_chars;
    buffer.cursor = if buffer.cursor >= old_front {
        buffer.cursor - old_front + new_front
    } else {
        buffer.cursor.min(new_front)
    };
    buffer.cursor = buffer.cursor.min(buffer.chars.len());
}
#[cfg(test)]
mod page_property_row_tests;
