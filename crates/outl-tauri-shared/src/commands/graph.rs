//! The page graph, as a command.
//!
//! **Nothing here decides what links to what.** The edges are
//! `outl_actions::BacklinkIndex::page_graph`, a fold over the same index
//! the backlinks panel reads, and the local graph is
//! `outl_actions::PageGraph::neighborhood`. This module is the lock and
//! offload adapter, and its one real decision is *which* index: the
//! host's cached slot, through `backlink_index_slot::with_backlink_index`,
//! so opening the graph warms the backlinks panel and the other way
//! round, and a warm
//! slot answers with hash lookups and no disk read (root `CLAUDE.md`
//! invariant 15: one `O(blocks)` build, asked for by two surfaces).
//!
//! Read-only: the graph is a projection of the index, never an `Op`.

use outl_actions::{list_pages, PageGraph};

use super::backlink_index_slot::{with_backlink_index, IndexNeed};
use crate::host::AppHost;
use crate::offload;

/// The page graph, or the local graph around `focus`.
///
/// `focus: None` is every page and every link. `Some(slug)` keeps the
/// pages within `depth` hops of it (default one, clamped to `1..=3` by
/// `PageGraph::neighborhood`); an unknown slug is an empty graph, not an
/// error, because the page may have been deleted between the click and
/// the fetch.
///
/// `journals: Some(false)` leaves journal days out (a journal `focus`
/// keeps itself). It is applied **before** the local walk, through
/// `PageGraph::without_journals`, so no hop is counted through a day the
/// user hid: filtering afterwards left every page reached only through
/// one as a dot linked to nothing. `None` keeps them.
///
/// `async` because a cold slot is an `O(blocks)` read of every `.md`:
/// it runs on the blocking pool, takes the workspace lock only to list
/// the pages and for the fold itself, and pays the build once for the
/// graph and the backlinks panel together.
pub async fn graph_snapshot<S: AppHost>(
    state: &S,
    focus: Option<String>,
    depth: Option<u8>,
    journals: Option<bool>,
) -> Result<PageGraph, String> {
    let root = state.storage_root()?;
    let workspace = state.workspace_arc();
    let index = state.backlink_index();
    let barrier = state.projection_writer().map(|w| w.barrier());
    offload::run("graph_snapshot", move || {
        // Page roots only: never block text, so a lazy vault stays lazy
        // (#179).
        let metas = offload::locked(&workspace, |ws| Ok(list_pages(ws)))?;
        let graph = with_backlink_index(
            &workspace,
            index.as_deref(),
            barrier.as_ref(),
            &root,
            &metas,
            IndexNeed::Linked,
            |idx, _| idx.page_graph(&metas),
        )?;
        let graph = if journals.unwrap_or(true) {
            graph
        } else {
            graph.without_journals(focus.as_deref())
        };
        Ok(match focus {
            Some(slug) => graph.neighborhood(&slug, depth.unwrap_or(1)),
            None => graph,
        })
    })
    .await
}
