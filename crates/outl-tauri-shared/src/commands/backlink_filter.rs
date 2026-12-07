//! The backlinks filter commands (#685, RFC 0683).
//!
//! **Nothing here decides what matches or where it is kept.** The predicate
//! and the facets are `outl_actions::backlinks_filter`, the synced storage is
//! `outl_actions::view_prefs`, and the write loop is `commands::view_prefs`;
//! the narrowing of a reply is `page_backlinks::shape_reply`. This module is
//! the IPC tail: hand the request to the one entry, `backlinks_reply`.

use outl_actions::{BacklinkFacet, BacklinkFilter};

use super::page_backlinks::{backlinks_reply, compute_backlink_facets_offloaded};
use super::view_prefs::ReplyWrite;
use crate::host::AppHost;
use crate::state::BacklinksReply;

/// Apply the client's edit of `slug`'s filter and return the re-filtered
/// reply.
///
/// The filter is **synced** (an `Op::SetProp` on the page root), so the
/// write is a three-way merge: `base` is the filter the client was looking
/// at (the reply's `backlinks_filter`, relabelled), `filter` is what the
/// user made of it, and only the difference lands on the stored value. A
/// clause a peer wrote since the client's last reply survives an unrelated
/// removal. A clause naming this page is refused with the
/// `BacklinkFilterError` sentence, which reaches the client's status line
/// verbatim, and nothing is written.
pub async fn set_backlinks_filter<S: AppHost>(
    state: &S,
    slug: String,
    base: BacklinkFilter,
    filter: BacklinkFilter,
) -> Result<BacklinksReply, String> {
    backlinks_reply(state, slug, Some(ReplyWrite::Filter { base, next: filter })).await
}

/// Candidate pages (with counts) for the filter popover. Only the popover
/// asks: this is `O(hits)` over the unfiltered direct backlinks.
pub async fn backlink_facets<S: AppHost>(
    state: &S,
    slug: String,
) -> Result<Vec<BacklinkFacet>, String> {
    let root = state.storage_root()?;
    let workspace = state.workspace_arc();
    let index = state.backlink_index();
    let barrier = state.projection_writer().map(|w| w.barrier());
    compute_backlink_facets_offloaded(workspace, index, barrier, root, slug).await
}
