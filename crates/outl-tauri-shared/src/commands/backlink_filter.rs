//! The backlinks filter commands (#685).
//!
//! **Nothing here decides what matches.** The predicate, the facets and the
//! per-device file are `outl_actions::backlinks_filter`; the narrowing of a
//! reply is `page_backlinks::shape_reply`. This module is the IPC tail:
//! take the host's slots and hand them to the one entry, `backlinks_reply`.

use outl_actions::{BacklinkFacet, BacklinkFilter};

use super::page_backlinks::{backlinks_reply, compute_backlink_facets_offloaded};
use crate::host::AppHost;
use crate::state::BacklinksReply;

/// Save `slug`'s filter (this device, per page id) and return the
/// re-filtered reply.
///
/// A clause naming this page is refused with the `BacklinkFilterError`
/// sentence, which reaches the client's status line verbatim. Filters
/// never travel: they are view state, not an op (root `CLAUDE.md`
/// invariant 7, and why `outl_actions::backlinks_filter::store` is
/// per-actor).
pub async fn set_backlinks_filter<S: AppHost>(
    state: &S,
    slug: String,
    filter: BacklinkFilter,
) -> Result<BacklinksReply, String> {
    backlinks_reply(state, slug, Some(filter)).await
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
