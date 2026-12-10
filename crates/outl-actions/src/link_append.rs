//! Land a block a deep link proposed (`outl://daily/…?append=…&key=…`).
//!
//! The parser (`deeplink`) and the confirmation belong to the clients'
//! backends; this module is the **write**, and the only one. It runs after
//! the user said yes.
//!
//! ## Where the idempotency key lives
//!
//! Nowhere on disk. The block's [`NodeId`] is derived from `(source, key)`
//! ([`append_id`]), and every descendant's id from its parent's id and its
//! position (`child_id`), the way the capture inbox uses the capture's ULID.
//! That buys four things at once:
//!
//! - **The `.md` and the sidecar stay ordinary** (invariant 2). No property,
//!   no hidden marker, nothing for an exporter or the query index to filter.
//! - **The lookup is `O(1)`** ([`lookup`]: one `contains`, one ancestor
//!   walk), so opening a link does not grow with the log (invariant 15).
//! - **Devices converge by construction** (invariant 7). Two devices that
//!   both open the link offline mint the same ids, and `do_op(Create)` on an
//!   existing node is a no-op, so they agree on one block, not two.
//! - **Who can write the key**: only this function, from a parsed URL the
//!   user confirmed. Who can read it: anyone who knows `(source, key)`.
//!
//! The known edge: the block's *text* is a Yrs edit minted per actor, so two
//! devices that confirm the same link while both offline can merge into
//! doubled text. Capture's drain has the same shape.
//!
//! ## Deleted is deleted
//!
//! A match under the trash is [`LinkAppendOutcome::Trashed`]: the id is
//! spent (`Create` on it would be a no-op anyway), so nothing is written and
//! the client tells the user it was added before and deleted since.

use chrono::NaiveDate;
use outl_core::hlc::HlcGenerator;
use outl_core::id::NodeId;
use outl_core::property::PropValue;
use outl_core::workspace::Workspace;
use outl_md::parse::OutlineNode;

use crate::block::create_with_explicit_id;
use crate::error::ActionError;
use crate::page::{open_journal, set_property};
use crate::tree::{enclosing_page_id, is_live, position_for_new_last_child};

mod pending;
#[cfg(test)]
mod tests;

pub use pending::{review, Expired, LinkAppendReview, PendingLinkAppend};

/// The id of the (first) block a link with this `(source, key)` creates.
///
/// `source` is part of the seed because two apps may both use a key like
/// `1`; a missing source is its own namespace.
pub fn append_id(source: Option<&str>, key: &str) -> NodeId {
    NodeId::from_seed(
        b"outl-link-append:",
        &format!("{}\n{key}", source.unwrap_or("")),
    )
}

/// The id of child number `index` of `parent` in a block a link created.
fn child_id(parent: NodeId, index: usize) -> NodeId {
    NodeId::from_seed(b"outl-link-append-child:", &format!("{parent}/{index}"))
}

/// The id of root number `index` when a link carries several top-level
/// blocks: the first is `first` itself, the rest derive from it.
fn root_id(first: NodeId, index: usize) -> NodeId {
    if index == 0 {
        return first;
    }
    NodeId::from_seed(b"outl-link-append-root:", &format!("{first}/{index}"))
}

/// What the workspace already holds for a `(source, key)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkAppendState {
    /// The block exists and is alive, on `page`.
    Live {
        /// The page root (journal or named page) the block sits under now.
        page: NodeId,
        /// The block the link created.
        block: NodeId,
    },
    /// The block was created and has been deleted since.
    Trashed,
    /// Nothing was ever written for this key.
    Absent,
}

/// Ask what a link with this `(source, key)` already did here. Pure read.
pub fn lookup(workspace: &Workspace, source: Option<&str>, key: &str) -> LinkAppendState {
    let block = append_id(source, key);
    if is_live(workspace, block) {
        return match enclosing_page_id(workspace, block) {
            Some(page) => LinkAppendState::Live { page, block },
            // A live node always reaches the root; this is a torn tree.
            None => LinkAppendState::Absent,
        };
    }
    if workspace.tree().contains(block) {
        LinkAppendState::Trashed
    } else {
        LinkAppendState::Absent
    }
}

/// What [`append_to_daily`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkAppendOutcome {
    /// New blocks were written. `block` is the first root, where a client
    /// lands.
    Created {
        /// The journal the blocks went to.
        page: NodeId,
        /// The first root block the link created.
        block: NodeId,
    },
    /// This key was already written and is alive: nothing was written.
    Existing {
        /// The page the block sits under now.
        page: NodeId,
        /// The block the earlier link created.
        block: NodeId,
    },
    /// This key was written once and the block was deleted: nothing was
    /// written.
    Trashed,
}

/// Append `markdown` as the last root blocks of the journal for `date`,
/// unless `(source, key)` already landed.
///
/// The markdown goes through the same parse a paste uses
/// ([`crate::paste`]), so `[[@Name]]`, properties and nesting behave alike.
/// Everything is ops in one batch; no `.md` is touched, the caller projects
/// the page (`commit_page`). The journal is opened (and created, template
/// included) only when something is going to be written.
pub fn append_to_daily(
    workspace: &mut Workspace,
    hlc: &HlcGenerator,
    date: NaiveDate,
    source: Option<&str>,
    key: &str,
    markdown: &str,
) -> Result<LinkAppendOutcome, ActionError> {
    match lookup(workspace, source, key) {
        LinkAppendState::Live { page, block } => {
            return Ok(LinkAppendOutcome::Existing { page, block })
        }
        LinkAppendState::Trashed => return Ok(LinkAppendOutcome::Trashed),
        LinkAppendState::Absent => {}
    }
    let roots = crate::paste::fragment_nodes(markdown);
    if roots.is_empty() {
        return Err(ActionError::EmptyLinkAppend);
    }

    let mut batch = workspace.begin_batch();
    let page = open_journal(&mut batch, hlc, date)?;
    let first = append_id(source, key);
    for (i, root) in roots.iter().enumerate() {
        materialise(&mut batch, hlc, page, root, root_id(first, i))?;
    }
    batch.commit()?;
    Ok(LinkAppendOutcome::Created { page, block: first })
}

/// Create `node` under `parent` with the given id, then its properties and
/// children with derived ids. The paste path's `append_forest` +
/// `apply_properties_forest`, with the id supplied instead of minted.
fn materialise(
    workspace: &mut Workspace,
    hlc: &HlcGenerator,
    parent: NodeId,
    node: &OutlineNode,
    id: NodeId,
) -> Result<(), ActionError> {
    let position = position_for_new_last_child(workspace, parent);
    create_with_explicit_id(workspace, hlc, id, parent, position, Some(&node.text))?;
    for (key, value) in &node.properties {
        set_property(
            workspace,
            hlc,
            id,
            key,
            Some(PropValue::Text(value.clone())),
        )?;
    }
    for (i, child) in node.children.iter().enumerate() {
        materialise(workspace, hlc, id, child, child_id(id, i))?;
    }
    Ok(())
}
