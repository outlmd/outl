//! Unlinked references: the blocks that name a page in plain text, and
//! the gesture that turns one mention into a `[[link]]`.
//!
//! **Nothing here matches or rewrites text.** The scan is the backlinks
//! index's (`BacklinkIndex::unlinked_for_page`) and the rewrite is
//! `outl_actions::link_unlinked_mention`; this is the lock and commit
//! discipline around them.
//!
//! The list is asked for only when the user opens it: the page-open path
//! and `page_backlinks` never build the unlinked half of the index.

use std::collections::HashMap;

use outl_actions::refusal::{
    ahead_of_log_notice, stale_backlink_block_unchanged_refusal, unlinked_mention_gone_text,
};
use outl_actions::{
    find_by_slug, link_unlinked_mention, page_meta as page_meta_action, sort_backlinks,
    ActionError, Backlink, UnlinkedRef,
};
use outl_core::id::NodeId;
use outl_core::workspace::Workspace;
use serde::Serialize;

use crate::commit::{finish_in_page_with_refresh, BacklinkRefresh};
use crate::helpers::{parse_node_id, reproject_stale_md, with_ws};
use crate::host::AppHost;
use crate::offload;
use crate::state::PageView;
use crate::surface::SURFACE;

use super::backlink_edit::{refuse_a_dead_row, row_is_live_on};
use super::backlink_index_slot::{with_backlink_index, IndexNeed};
use super::view_prefs;

/// How many mentions one reply carries. A short page title can match
/// thousands of blocks; `total` keeps the scale.
pub const UNLINKED_REFERENCE_CAP: usize = 200;

/// Reply of `page_unlinked_references`.
#[derive(Debug, Clone, Serialize)]
pub struct PageUnlinkedReferences {
    /// In the page's backlinks order, at most [`UNLINKED_REFERENCE_CAP`].
    pub references: Vec<UnlinkedRef>,
    /// How many mentions exist, including the ones past the cap.
    pub total: usize,
}

/// The unlinked references of the page `slug`, off the IPC thread.
///
/// The first ask upgrades the cached index to one that matches unlinked
/// mentions, reading every `.md` with no lock held. Sorting and the cap
/// run after the locks drop.
pub async fn page_unlinked_references<S: AppHost>(
    state: &S,
    slug: String,
) -> Result<PageUnlinkedReferences, String> {
    let root = state.storage_root()?;
    let workspace = state.workspace_arc();
    let index = state.backlink_index();
    let barrier = state.projection_writer().map(|w| w.barrier());
    offload::run("page_unlinked_references", move || {
        let phase1 = view_prefs::read(&workspace, &slug)?;
        let order = phase1
            .order
            .unwrap_or_else(|| outl_config::load().display.backlinks_order);
        let references = with_backlink_index(
            &workspace,
            index.as_deref(),
            barrier.as_ref(),
            &root,
            &phase1.metas,
            IndexNeed::Unlinked,
            |idx, ws| idx.unlinked_for_page(ws, &phase1.meta),
        )?;
        Ok(sort_and_cap(references, order.newest_first()))
    })
    .await
}

/// Order the rows as the linked references are ordered, then cap them.
/// The sort is `sort_backlinks` itself, so `matched` is set aside and
/// rejoined by block id.
fn sort_and_cap(rows: Vec<UnlinkedRef>, newest_first: bool) -> PageUnlinkedReferences {
    let total = rows.len();
    let mut matched = HashMap::with_capacity(total);
    let mut links: Vec<Backlink> = rows
        .into_iter()
        .map(|row| {
            matched.insert(row.backlink.block_id.clone(), row.matched);
            row.backlink
        })
        .collect();
    sort_backlinks(&mut links, newest_first);
    links.truncate(UNLINKED_REFERENCE_CAP);
    let references = links
        .into_iter()
        .filter_map(|backlink| {
            let matched = matched.remove(&backlink.block_id)?;
            Some(UnlinkedRef { backlink, matched })
        })
        .collect();
    PageUnlinkedReferences { references, total }
}

/// Link the mention in `block_id`, on the page `source_slug`, to the page
/// `target_slug`. Replies with the **source** page's view.
///
/// Refused, writing no op, when the block is gone or left that page, when
/// the page's `.md` holds lines the op log does not (the rewrite is
/// computed from the logged text, while the row was drawn from the file),
/// and when the block no longer holds an unlinked mention.
pub fn link_unlinked_reference<S: AppHost>(
    state: &S,
    target_slug: String,
    source_slug: String,
    block_id: String,
) -> Result<PageView, String> {
    let node = parse_node_id(&block_id)?;
    let (target, page) = with_ws(state, |ws| {
        let target = page_meta_action(ws, page_named(ws, &target_slug)?)
            .ok_or_else(|| format!("page not found: {target_slug}"))?;
        Ok((target, page_named(ws, &source_slug)?))
    })?;
    refuse_a_dead_row(state, page, node, stale_backlink_block_unchanged_refusal)?;
    let root = state.storage_root()?;
    let outcome = with_ws(state, |ws| {
        Ok(reproject_stale_md(
            ws,
            &root,
            page,
            "link_unlinked_reference",
        ))
    })?;
    if let Some(info) = outcome.ahead_of_log {
        return Err(ahead_of_log_notice(SURFACE, info.lines, &info.sample).one_line());
    }
    // One block of one page changes, so the index is patched, not dropped:
    // the refetches after a click find it warm.
    let mut refused = None;
    finish_in_page_with_refresh(state, page, BacklinkRefresh::PatchPage, |ws| {
        if !row_is_live_on(ws, page, node) {
            refused = Some(stale_backlink_block_unchanged_refusal(ws, node));
        } else if link_unlinked_mention(ws, state.hlc(), node, &target)?.is_none() {
            refused = Some(unlinked_mention_gone_text());
        } else {
            return Ok(());
        }
        // Any error stops the commit; `refused` carries the sentence.
        Err(ActionError::NotInTree(node.to_string()))
    })
    .map(|((), view)| view)
    .map_err(|e| refused.map_or(e, str::to_string))
}

fn page_named(ws: &Workspace, slug: &str) -> Result<NodeId, String> {
    find_by_slug(ws, slug).ok_or_else(|| format!("page not found: {slug}"))
}
