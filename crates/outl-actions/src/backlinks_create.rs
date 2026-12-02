//! Where a block made **from a backlink row** lands.
//!
//! A backlink row draws a citing block and the subtree under it, and
//! nothing else of the page it lives on. So "a new block below this row"
//! has to land somewhere that subtree holds, or the user is left with an
//! empty block on a page they are not reading and a sentence telling them
//! to go there. Everything done in a backlink has to be doable from the
//! backlink.
//!
//! The rule, and the single owner of it for every client:
//!
//! - **Below a citing row (depth 0)** is the citing block's **first
//!   child**: the row drawn directly under it. A sibling there cites
//!   nothing, so no row could ever draw it. A folded citing block is
//!   unfolded in the same batch, or the GUIs (which honour the fold on a
//!   backlink row) would hide the child that was just made.
//! - **Above a citing row** stays the sibling before it. There is no row
//!   above a reference inside its own subtree, so this is the one gesture
//!   whose result is not drawn; the client says where it went.
//! - **On a descendant row (depth > 0)** both sides are the sibling, as in
//!   the outline: a sibling of a shown descendant is inside the drawn
//!   subtree already.
//!
//! It lives here, not in a client, because three clients make this
//! decision — the TUI calls [`create_from_backlink_row`] directly and both
//! GUIs reach it through `create_backlink_sibling` — and a second copy is
//! how `o` starts meaning one thing on the phone and another in the
//! terminal.
//!
//! Liveness is the caller's gate, as for every cross-page gesture: the
//! row's `(page, block)` pair is checked against the page before this runs
//! (`row_is_live_on` on the Tauri side). The primitives below still refuse
//! a block that is not live, so a caller that forgets gets an error rather
//! than a block in the trash.

use outl_core::hlc::HlcGenerator;
use outl_core::id::NodeId;
use outl_core::workspace::Workspace;

use crate::block::{create_after, create_before, create_first_child};
use crate::collapsed::set_block_collapsed;
use crate::error::ActionError;
use crate::tree::is_live;

/// Which chord the user pressed on the row: `o` or `O`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowSide {
    /// `o`, "new block below".
    Below,
    /// `O`, "new block above".
    Above,
}

/// Where the new block goes, relative to the row's block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowLanding {
    /// The row's block's first child, unfolding the block if needed.
    FirstChild,
    /// The sibling right after the row's block.
    After,
    /// The sibling right before the row's block.
    Before,
}

impl RowLanding {
    /// The rule: `o` on a citing row (`row_depth == 0`) makes a first
    /// child, every other case is the outline's sibling.
    #[must_use]
    pub fn for_row(side: RowSide, row_depth: usize) -> Self {
        match (side, row_depth) {
            (RowSide::Below, 0) => Self::FirstChild,
            (RowSide::Below, _) => Self::After,
            (RowSide::Above, _) => Self::Before,
        }
    }

    /// Whether a row will draw the new block once the backlinks are asked
    /// again. `false` only for the sibling above a citing row, which is
    /// the one case a client has to tell the user about.
    #[must_use]
    pub fn is_drawn(self, row_depth: usize) -> bool {
        !matches!(self, Self::Before if row_depth == 0)
    }
}

/// Create an empty block for `o` / `O` on the backlink row showing
/// `node`, at `row_depth` (0 for the citing block), and return its id.
///
/// [`RowLanding::FirstChild`] is a composite (an unfold and a create), so
/// it runs in one batch: one flush per destination, and a crash cannot
/// leave the unfold without the block it was for.
pub fn create_from_backlink_row(
    workspace: &mut Workspace,
    hlc: &HlcGenerator,
    node: NodeId,
    side: RowSide,
    row_depth: usize,
) -> Result<NodeId, ActionError> {
    match RowLanding::for_row(side, row_depth) {
        RowLanding::After => create_after(workspace, hlc, node, Some("")),
        RowLanding::Before => create_before(workspace, hlc, node, Some("")),
        RowLanding::FirstChild => {
            // Before the unfold, not only inside `create_first_child`: a
            // refused create must write nothing, and a batch that is
            // dropped still persists the fold it already applied.
            if !is_live(workspace, node) {
                return Err(ActionError::NotInTree(node.to_string()));
            }
            let mut batch = workspace.begin_batch();
            let ws: &mut Workspace = &mut batch;
            if ws.tree().is_collapsed(node) {
                set_block_collapsed(ws, hlc, node, false)?;
            }
            let id = create_first_child(ws, hlc, node, Some(""))?;
            batch.commit()?;
            Ok(id)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{append_block, delete};
    use crate::page::{open_or_create, PageKind};
    use crate::tree::children_of;
    use outl_core::id::ActorId;

    fn setup() -> (Workspace, HlcGenerator, NodeId) {
        let actor = ActorId::new();
        let hlc = HlcGenerator::new(actor);
        let mut ws = Workspace::open_in_memory(actor).expect("in-memory workspace");
        let page = open_or_create(&mut ws, &hlc, "notes", "Notes", PageKind::Page)
            .expect("a page to hang the blocks off");
        (ws, hlc, page)
    }

    fn kids(ws: &Workspace, parent: NodeId) -> Vec<NodeId> {
        children_of(ws, parent)
            .into_iter()
            .map(|(id, _)| id)
            .collect()
    }

    #[test]
    fn the_rule_is_a_child_only_below_a_citing_row() {
        assert_eq!(
            RowLanding::for_row(RowSide::Below, 0),
            RowLanding::FirstChild
        );
        assert_eq!(RowLanding::for_row(RowSide::Above, 0), RowLanding::Before);
        for depth in 1..=4 {
            assert_eq!(
                RowLanding::for_row(RowSide::Below, depth),
                RowLanding::After
            );
            assert_eq!(
                RowLanding::for_row(RowSide::Above, depth),
                RowLanding::Before
            );
        }
    }

    #[test]
    fn only_the_sibling_above_a_citing_row_is_not_drawn() {
        for side in [RowSide::Below, RowSide::Above] {
            for depth in 0..=4 {
                let drawn = RowLanding::for_row(side, depth).is_drawn(depth);
                assert_eq!(drawn, !(side == RowSide::Above && depth == 0));
            }
        }
    }

    /// The reported bug: `o` on a citing row made a sibling that cites
    /// nothing. It is now the first child, ahead of the children already
    /// there, so it is the row directly under the reference.
    #[test]
    fn below_a_citing_block_lands_first_among_its_children() {
        let (mut ws, hlc, page) = setup();
        let citing = append_block(&mut ws, &hlc, Some(page), Some("see [[target]]")).unwrap();
        let old = append_block(&mut ws, &hlc, Some(citing), Some("old child")).unwrap();

        let new = create_from_backlink_row(&mut ws, &hlc, citing, RowSide::Below, 0).unwrap();

        assert_eq!(kids(&ws, citing), vec![new, old]);
        assert_eq!(kids(&ws, page), vec![citing], "no sibling on the page");
        assert_eq!(ws.block_text(new).unwrap_or_default(), "");
    }

    #[test]
    fn below_a_leaf_citing_block_is_its_only_child() {
        let (mut ws, hlc, page) = setup();
        let citing = append_block(&mut ws, &hlc, Some(page), Some("see [[target]]")).unwrap();
        let new = create_from_backlink_row(&mut ws, &hlc, citing, RowSide::Below, 0).unwrap();
        assert_eq!(kids(&ws, citing), vec![new]);
    }

    /// A folded citing block hides its children on the GUIs, so the
    /// block the user is about to type in would be invisible.
    #[test]
    fn a_folded_citing_block_is_unfolded_so_the_child_shows() {
        let (mut ws, hlc, page) = setup();
        let citing = append_block(&mut ws, &hlc, Some(page), Some("see [[target]]")).unwrap();
        append_block(&mut ws, &hlc, Some(citing), Some("child")).unwrap();
        set_block_collapsed(&mut ws, &hlc, citing, true).unwrap();

        create_from_backlink_row(&mut ws, &hlc, citing, RowSide::Below, 0).unwrap();

        assert!(!ws.tree().is_collapsed(citing));
    }

    /// An open citing block gets no `SetCollapsed` op: the gesture must
    /// not grow every device's log with a fold write that changed nothing.
    #[test]
    fn an_open_citing_block_gets_no_fold_write() {
        let (mut ws, hlc, page) = setup();
        let citing = append_block(&mut ws, &hlc, Some(page), Some("see [[target]]")).unwrap();
        let before = ws.log().len();
        create_from_backlink_row(&mut ws, &hlc, citing, RowSide::Below, 0).unwrap();
        // One `Op::Create`; the empty text writes no `Op::Edit`.
        assert_eq!(ws.log().len(), before + 1);
    }

    #[test]
    fn descendant_rows_and_above_keep_the_outline_sibling() {
        let (mut ws, hlc, page) = setup();
        let citing = append_block(&mut ws, &hlc, Some(page), Some("see [[target]]")).unwrap();
        let child = append_block(&mut ws, &hlc, Some(citing), Some("child")).unwrap();

        let below = create_from_backlink_row(&mut ws, &hlc, child, RowSide::Below, 1).unwrap();
        let above = create_from_backlink_row(&mut ws, &hlc, child, RowSide::Above, 1).unwrap();
        assert_eq!(kids(&ws, citing), vec![above, child, below]);

        let before = create_from_backlink_row(&mut ws, &hlc, citing, RowSide::Above, 0).unwrap();
        assert_eq!(kids(&ws, page), vec![before, citing]);
    }

    /// A folded block a peer trashed: the refusal must not leave the
    /// unfold behind in the log.
    #[test]
    fn a_trashed_folded_block_is_refused_with_no_fold_write() {
        let (mut ws, hlc, page) = setup();
        let citing = append_block(&mut ws, &hlc, Some(page), Some("see [[target]]")).unwrap();
        append_block(&mut ws, &hlc, Some(citing), Some("child")).unwrap();
        set_block_collapsed(&mut ws, &hlc, citing, true).unwrap();
        delete(&mut ws, &hlc, citing).unwrap();
        let before = ws.log().len();

        let err = create_from_backlink_row(&mut ws, &hlc, citing, RowSide::Below, 0).unwrap_err();

        assert!(matches!(err, ActionError::NotInTree(_)));
        assert_eq!(ws.log().len(), before, "no op for a refused create");
    }

    /// A first child at the floor key has no slot beneath it, so the
    /// direct mint falls back to `create_before`'s `vacate`.
    #[test]
    fn a_first_child_on_the_floor_key_still_gets_a_block_ahead_of_it() {
        let (mut ws, hlc, page) = setup();
        let citing = append_block(&mut ws, &hlc, Some(page), Some("see [[target]]")).unwrap();
        let floor = append_block(&mut ws, &hlc, Some(citing), Some("floor")).unwrap();
        assert_eq!(
            ws.tree().position(floor),
            Some(&outl_core::fractional::Fractional::first()),
            "the fixture's first child sits on the floor key"
        );
        let new = create_from_backlink_row(&mut ws, &hlc, citing, RowSide::Below, 0).unwrap();
        assert_eq!(kids(&ws, citing)[0], new);
    }

    #[test]
    fn a_trashed_row_block_is_refused_not_created_under() {
        let (mut ws, hlc, page) = setup();
        let citing = append_block(&mut ws, &hlc, Some(page), Some("see [[target]]")).unwrap();
        delete(&mut ws, &hlc, citing).unwrap();
        let before = ws.log().len();

        let err = create_from_backlink_row(&mut ws, &hlc, citing, RowSide::Below, 0).unwrap_err();

        assert!(matches!(err, ActionError::NotInTree(_)));
        assert_eq!(ws.log().len(), before, "no op for a refused create");
    }
}
