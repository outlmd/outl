//! Insert a new block relative to an existing one.
//!
//! The `create_before` / `create_after` pair and their
//! `*_or_append` fallbacks. One concern lives here and nowhere else:
//!
//! - **the stale anchor**, because a client's selected-block id
//!   survives a peer reload, an external `.md` edit and a reconcile
//!   that re-minted the id. Every GUI routes "new block above / below
//!   the selection" through the `*_or_append` pair so the fallback
//!   cannot drift between them.

use outl_core::fractional::Fractional;
use outl_core::hlc::HlcGenerator;
use outl_core::id::NodeId;
use outl_core::workspace::Workspace;

use crate::error::ActionError;
use crate::tree::{interior_between, position_before};

use super::create::{append_block, create_with_position};
use super::ensure_live;
use super::slot::{slot_after, vacate};

/// Insert a new sibling immediately after `after`, sharing the same
/// parent.
pub fn create_after(
    workspace: &mut Workspace,
    hlc: &HlcGenerator,
    after: NodeId,
    text: Option<&str>,
) -> Result<NodeId, ActionError> {
    ensure_live(workspace, after)?;
    let parent = workspace
        .tree()
        .parent(after)
        .ok_or_else(|| ActionError::NotInTree(after.to_string()))?;
    let position = slot_after(workspace, hlc, after)?;
    create_with_position(workspace, hlc, parent, position, text)
}

/// Insert a sibling after `after`, falling back to appending at the end
/// of `page` when `after` is no longer in the tree.
///
/// The frontend's selected-block id can go stale — a peer reload, an
/// external `.md` edit, or a reconcile that re-minted the block's id
/// leaves `after` pointing at a node no longer in the tree. Rather than
/// surfacing `block <id> is not in the tree` when the user just hit `o`
/// (or Enter for a new block), this appends the new block at the end of
/// `page` so the keystroke still produces a block.
///
/// Every GUI client (desktop, mobile) routes "new block after the
/// selection" through here so the stale-anchor fallback can't drift
/// between them — it used to be duplicated inline in each `create_block`
/// Tauri command.
pub fn create_after_or_append(
    workspace: &mut Workspace,
    hlc: &HlcGenerator,
    page: NodeId,
    after: NodeId,
    text: Option<&str>,
) -> Result<NodeId, ActionError> {
    match create_after(workspace, hlc, after, text) {
        Err(ActionError::NotInTree(_)) => append_in_page(workspace, hlc, page, text),
        other => other,
    }
}

/// The fallback half of both `*_or_append` pairs: append at the end of
/// `page`, **but only if that page can still hold a block.**
///
/// `append_block` does not ask. `create_with_explicit_id` applies the
/// `Op::Create` unconditionally and then calls `edit_text`, which *does*
/// ask ([`ensure_live`]) — so appending under a trashed page landed an
/// empty block in the op log, under a parent nobody can see, discarded the
/// text, and returned `NotInTree` naming the node it had just created.
/// One junk op per attempt, and a client that retries writes another.
///
/// That is reachable whenever a peer deletes the page while an editor is
/// open here: the anchor is trashed with it, so `create_after` fails and
/// this is where the keystroke went. Refusing **before** the `Create`
/// leaves the log clean and hands the caller a `NotInTree` naming the
/// *page*, which is the thing that actually went away.
fn append_in_page(
    workspace: &mut Workspace,
    hlc: &HlcGenerator,
    page: NodeId,
    text: Option<&str>,
) -> Result<NodeId, ActionError> {
    // `ensure_live` reaches `ensure_in_tree`, which asks `contains` — and
    // that answers **no** for `NodeId::root()`, an implicit parent that
    // never appears in `Tree::nodes`. Third instance of the question
    // `move_under`'s destination check and `trash::landing_for` just
    // stopped asking, introduced by the guard that removed them.
    //
    // No caller reaches it today (all five pass a real page root), which is
    // exactly why it would have survived until one did. Root is never
    // trashed, so skipping the whole check for it is the same verdict.
    if page != NodeId::root() {
        ensure_live(workspace, page)?;
    }
    append_block(workspace, hlc, Some(page), text)
}

/// Insert a new sibling immediately before `before`, sharing the same
/// parent.
///
/// Mirror of [`create_after`] for the "open a block above this one"
/// gesture (vim `O`, the desktop's `Cmd/Ctrl+Shift+Enter` with the
/// caret at column 0). The new block lands between `before` and its
/// preceding sibling, so the fractional index is computed by
/// [`position_before`].
///
/// **One case cannot be honoured, and it is a property of the index,
/// not a bug**: when the gap on *both* sides of `before` is empty there
/// is no key to mint and no slot to shift into, so the new block shares
/// `before`'s key and `tree::sort_siblings`' `NodeId` tiebreak decides
/// which of the two comes first. What the fallback below guarantees in
/// exchange is that no existing sibling moves. See the comment on that
/// branch.
pub fn create_before(
    workspace: &mut Workspace,
    hlc: &HlcGenerator,
    before: NodeId,
    text: Option<&str>,
) -> Result<NodeId, ActionError> {
    ensure_live(workspace, before)?;
    let parent = workspace
        .tree()
        .parent(before)
        .ok_or_else(|| ActionError::NotInTree(before.to_string()))?;

    if let Some(position) = position_before(workspace, before) {
        return create_with_position(workspace, hlc, parent, position, text);
    }

    // No representable slot beneath `before`. [`position_before`] names
    // the three shapes that get here: `before` at the fractional floor
    // (`Fractional::first()`), `before` tied with its predecessor, or a
    // predecessor exactly one `a` below it. Free the key `before` is
    // sitting on and drop the new block into it, so it lands ahead of
    // `before` while every sibling keeps its relative order.
    //
    // [`vacate`] owns what happens when the gap *above* `before` is
    // empty too — it returns the key without moving anything, and the
    // new block then shares it with `before`. `slot_after` leans on the
    // same primitive from the other side; this used to be written out
    // here, which is why only one of the two directions had it.
    let freed = vacate(workspace, hlc, before)?;
    create_with_position(workspace, hlc, parent, freed, text)
}

/// Insert a sibling before `before`, falling back to appending at the end
/// of `page` when `before` is no longer in the tree.
///
/// The `create_before` counterpart of [`create_after_or_append`], for the
/// "open a block above this one" gesture (vim `O`, `Cmd/Ctrl+Shift+Enter` at
/// column 0). Same stale-anchor reality: a peer reload / re-mint can leave
/// `before` pointing at a node no longer in the tree, and appending the new
/// block at the page end beats surfacing `block <id> is not in the tree` when
/// the user just hit `O`. Every GUI client routes "new block above" through
/// here so the fallback can't drift.
pub fn create_before_or_append(
    workspace: &mut Workspace,
    hlc: &HlcGenerator,
    page: NodeId,
    before: NodeId,
    text: Option<&str>,
) -> Result<NodeId, ActionError> {
    match create_before(workspace, hlc, before, text) {
        Err(ActionError::NotInTree(_)) => append_in_page(workspace, hlc, page, text),
        other => other,
    }
}

/// Insert a new block as the **first** child of `parent`.
///
/// The counterpart of [`super::create_under`], which appends as the last
/// child. A first child is the row drawn directly under its parent, so it
/// is where "a new block below this one" lands when the only place the
/// user can see is the parent's own subtree (a backlink row).
///
/// Refuses a `parent` that is not live, which `create_under` does not:
/// `create_with_explicit_id` applies the `Op::Create` unconditionally, and
/// a block minted under a trashed parent is a block nobody can see.
///
/// One [`crate::tree::children_of`] scan, the right cost for a single
/// keystroke. The scan already holds the first child's position, so the
/// key below it is asked of `tree::interior_between` directly, the same
/// question [`crate::tree::position_before`] asks. Only when that gap has
/// no interior (a first child on the floor key) does it go through
/// [`create_before`], whose `vacate` is the one owner of freeing a
/// neighbour's key: this function never moves an existing sibling itself.
/// Without children it is the floor key, as for any first block.
pub fn create_first_child(
    workspace: &mut Workspace,
    hlc: &HlcGenerator,
    parent: NodeId,
    text: Option<&str>,
) -> Result<NodeId, ActionError> {
    ensure_live(workspace, parent)?;
    let Some((first, first_pos)) = crate::tree::children_of(workspace, parent)
        .into_iter()
        .next()
    else {
        return create_with_position(workspace, hlc, parent, Fractional::first(), text);
    };
    match interior_between(None, Some(&first_pos)) {
        Some(position) => create_with_position(workspace, hlc, parent, position, text),
        None => create_before(workspace, hlc, first, text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use outl_core::id::ActorId;

    fn new_workspace() -> (Workspace, HlcGenerator) {
        let actor = ActorId::new();
        (
            Workspace::open_in_memory(actor).unwrap(),
            HlcGenerator::new(actor),
        )
    }

    /// Regression: when the anchor has children, `create_after` must
    /// return the id of the brand-new sibling — not a descendant.
    ///
    /// Why: clients used to skip this return value and recover the new
    /// id by walking the refreshed outline (`flat[idx + 1]` after the
    /// anchor). That walk lands on `anchor.children[0]` instead of the
    /// new sibling whenever the anchor has expanded children, and the
    /// next `edit_text` would target a stale id and surface
    /// `block <ULID> is not in the tree` toasts on blur. The fix is
    /// to make every Tauri `create_block` command propagate
    /// `create_after`'s `NodeId` to the frontend; this test pins the
    /// contract on the `outl-actions` side so the regression cannot
    /// silently reappear.
    #[test]
    fn create_after_returns_new_sibling_not_a_child_of_anchor() {
        let (mut ws, hlc) = new_workspace();
        let anchor = append_block(&mut ws, &hlc, None, Some("anchor")).unwrap();
        let child = append_block(&mut ws, &hlc, Some(anchor), Some("child")).unwrap();

        let new_id = create_after(&mut ws, &hlc, anchor, Some("sibling")).unwrap();

        assert_ne!(new_id, child, "must not return the existing child");
        assert_eq!(
            ws.tree().parent(new_id),
            ws.tree().parent(anchor),
            "new block must be a sibling of the anchor (same parent)"
        );
        assert_eq!(ws.block_text(new_id).as_deref(), Some("sibling"));
    }

    #[test]
    fn create_after_or_append_inserts_sibling_when_anchor_is_live() {
        use crate::page::{open_or_create, PageKind};
        let (mut ws, hlc) = new_workspace();
        let page = open_or_create(&mut ws, &hlc, "p", "P", PageKind::Page).unwrap();
        let a = append_block(&mut ws, &hlc, Some(page), Some("a")).unwrap();
        let b = create_after_or_append(&mut ws, &hlc, page, a, Some("b")).unwrap();
        // Live anchor → ordinary sibling right after `a`.
        let kids: Vec<String> = crate::tree::children_of(&ws, page)
            .into_iter()
            .map(|(id, _)| ws.block_text(id).unwrap_or_default())
            .collect();
        assert_eq!(kids, vec!["a", "b"]);
        assert_eq!(ws.block_text(b).as_deref(), Some("b"));
    }

    #[test]
    fn create_after_or_append_falls_back_to_page_end_when_anchor_missing() {
        use crate::page::{open_or_create, PageKind};
        let (mut ws, hlc) = new_workspace();
        let page = open_or_create(&mut ws, &hlc, "p", "P", PageKind::Page).unwrap();
        let _a = append_block(&mut ws, &hlc, Some(page), Some("a")).unwrap();
        // A stale/re-minted id the frontend still holds: never created, so
        // it is NOT in the tree (the `o`-after-reconcile crash source). The
        // fallback must append at the page end, never error.
        let ghost = NodeId::new();
        let created = create_after_or_append(&mut ws, &hlc, page, ghost, Some("new")).unwrap();
        let kids: Vec<String> = crate::tree::children_of(&ws, page)
            .into_iter()
            .map(|(id, _)| ws.block_text(id).unwrap_or_default())
            .collect();
        assert_eq!(kids, vec!["a", "new"]);
        assert_eq!(ws.block_text(created).as_deref(), Some("new"));
    }

    #[test]
    fn create_before_or_append_inserts_sibling_when_anchor_is_live() {
        use crate::page::{open_or_create, PageKind};
        let (mut ws, hlc) = new_workspace();
        let page = open_or_create(&mut ws, &hlc, "p", "P", PageKind::Page).unwrap();
        let a = append_block(&mut ws, &hlc, Some(page), Some("a")).unwrap();
        // Live anchor → ordinary sibling right before `a`.
        let b = create_before_or_append(&mut ws, &hlc, page, a, Some("b")).unwrap();
        let kids: Vec<String> = crate::tree::children_of(&ws, page)
            .into_iter()
            .map(|(id, _)| ws.block_text(id).unwrap_or_default())
            .collect();
        assert_eq!(kids, vec!["b", "a"]);
        assert_eq!(ws.block_text(b).as_deref(), Some("b"));
    }

    #[test]
    fn create_before_or_append_falls_back_to_page_end_when_anchor_missing() {
        use crate::page::{open_or_create, PageKind};
        let (mut ws, hlc) = new_workspace();
        let page = open_or_create(&mut ws, &hlc, "p", "P", PageKind::Page).unwrap();
        let _a = append_block(&mut ws, &hlc, Some(page), Some("a")).unwrap();
        // A stale/re-minted id (a concurrent sync reload dropped the block the
        // frontend still points at): the `O`/new-block-above counterpart of the
        // `o` crash. The fallback must append at the page end, never error.
        let ghost = NodeId::new();
        let created = create_before_or_append(&mut ws, &hlc, page, ghost, Some("new")).unwrap();
        let kids: Vec<String> = crate::tree::children_of(&ws, page)
            .into_iter()
            .map(|(id, _)| ws.block_text(id).unwrap_or_default())
            .collect();
        assert_eq!(kids, vec!["a", "new"]);
        assert_eq!(ws.block_text(created).as_deref(), Some("new"));
    }

    #[test]
    fn create_before_inserts_sibling_directly_ahead_of_anchor() {
        let (mut ws, hlc) = new_workspace();
        let a = append_block(&mut ws, &hlc, None, Some("a")).unwrap();
        let b = append_block(&mut ws, &hlc, None, Some("b")).unwrap();

        let new_id = create_before(&mut ws, &hlc, b, Some("between")).unwrap();

        assert_eq!(
            ws.tree().parent(new_id),
            ws.tree().parent(b),
            "new block must be a sibling of the anchor (same parent)"
        );
        let order: Vec<_> = crate::tree::children_of(&ws, NodeId::root())
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(order, vec![a, new_id, b], "new block lands between a and b");
        assert_eq!(ws.block_text(new_id).as_deref(), Some("between"));
    }

    #[test]
    fn create_before_first_child_lands_at_the_front() {
        let (mut ws, hlc) = new_workspace();
        let a = append_block(&mut ws, &hlc, None, Some("a")).unwrap();

        let new_id = create_before(&mut ws, &hlc, a, Some("head")).unwrap();

        let order: Vec<_> = crate::tree::children_of(&ws, NodeId::root())
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(
            order,
            vec![new_id, a],
            "new block becomes the first sibling"
        );
    }

    #[test]
    fn create_before_first_of_many_reorders_via_floor_shift() {
        let (mut ws, hlc) = new_workspace();
        let a = append_block(&mut ws, &hlc, None, Some("a")).unwrap();
        let b = append_block(&mut ws, &hlc, None, Some("b")).unwrap();
        let c = append_block(&mut ws, &hlc, None, Some("c")).unwrap();

        // `a` sits at the fractional floor; inserting before it must
        // shift `a` up and keep b / c in order.
        let new_id = create_before(&mut ws, &hlc, a, Some("head")).unwrap();

        let order: Vec<_> = crate::tree::children_of(&ws, NodeId::root())
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(order, vec![new_id, a, b, c]);
    }

    /// The stale-anchor fallback exists for exactly this: a peer deleted
    /// the block the user was standing on between their read and their
    /// Enter. It keyed on `NotInTree`, which a trashed anchor does not
    /// raise — invariant 6 keeps its record — so the new block was built
    /// as a sibling **inside the trash**, and the keystroke vanished.
    #[test]
    fn a_trashed_anchor_appends_to_the_page_instead_of_the_trash() {
        let (mut ws, hlc) = new_workspace();
        let page = crate::block::append_block(&mut ws, &hlc, None, Some("page")).unwrap();
        let anchor = crate::block::append_block(&mut ws, &hlc, Some(page), Some("anchor")).unwrap();
        crate::block::delete(&mut ws, &hlc, anchor).unwrap();

        let made = create_after_or_append(&mut ws, &hlc, page, anchor, Some("new")).unwrap();

        assert_eq!(
            ws.tree().parent(made),
            Some(page),
            "the new block belongs to the page the user was looking at"
        );
        assert_ne!(ws.tree().parent(made), Some(outl_core::id::NodeId::trash()));
    }

    /// The fallback's own target can be gone — a peer deletes the page
    /// while an editor is open here, so the anchor is trashed *with* it.
    ///
    /// `append_block` does not check its parent and `create_with_explicit_id`
    /// applies the `Op::Create` before `edit_text` refuses, so this used to
    /// land an empty block under the trashed page, discard the text, and
    /// still return `NotInTree`. The op is the part that mattered: it is
    /// permanent, invisible, and one more arrives on every retry.
    #[test]
    fn a_trashed_page_refuses_the_fallback_before_writing_an_op() {
        use crate::page::{open_or_create, PageKind};
        let (mut ws, hlc) = new_workspace();
        let page = open_or_create(&mut ws, &hlc, "notes", "Notes", PageKind::Page).unwrap();
        let anchor = append_block(&mut ws, &hlc, Some(page), Some("anchor")).unwrap();
        crate::page::delete(&mut ws, &hlc, "notes").unwrap();
        let log_before = ws.log().len();

        for result in [
            create_after_or_append(&mut ws, &hlc, page, anchor, Some("typed")),
            create_before_or_append(&mut ws, &hlc, page, anchor, Some("typed")),
        ] {
            assert!(
                matches!(result, Err(ActionError::NotInTree(_))),
                "a trashed page cannot hold a block, got {result:?}"
            );
        }
        assert_eq!(
            ws.log().len(),
            log_before,
            "the refusal must come before the `Op::Create`, or the trash \
             collects one empty block per attempt"
        );
        // Not `is_empty()`: deleting the page is one `Op::Move` on its
        // root, so `anchor` still points at `page` (invariant 6). What must
        // not appear is a *new* child.
        let kids: Vec<NodeId> = crate::tree::children_of(&ws, page)
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(
            kids,
            vec![anchor],
            "nothing new may land under a trashed page"
        );
    }
}
