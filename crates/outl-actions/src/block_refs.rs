//! Incoming block references: how many blocks cite a block, and which.
//!
//! The data is `WorkspaceIndex::block_refs_to`, the reverse map the CLI's
//! `outl backlinks block` and MCP's `outl_block_refs` already read. This
//! module is the single owner of what the number **means**: the count is
//! the number of distinct citing blocks, whether each one wrote
//! `((blk-...))` or `!((blk-...))`. The index holds one edge per
//! occurrence, so a block that cites the same target twice would
//! otherwise count twice.
//!
//! The list half rebuilds each citing block as the same [`Backlink`] the
//! page backlinks panel renders, so every client reuses its row.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use outl_core::id::NodeId;
use outl_md::index::WorkspaceIndex;
use tracing::debug;

use crate::backlinks::Backlink;
use crate::backlinks_crumbs::CrumbFrame;
use crate::backlinks_index::{backlink_from_parsed, capped_subtree};
use crate::journal::page_md_path;
use crate::outline::{read_page_outline_readonly, OutlineNode};
use crate::page::PageMeta;

/// The distinct citing blocks of `id`, as `(slug, outline path)`, in page
/// then outline order.
fn citing_blocks(index: &WorkspaceIndex, id: NodeId) -> BTreeSet<(&str, &[usize])> {
    index
        .block_refs_to(id)
        .iter()
        .map(|r| (r.source_slug.as_str(), r.source_block_path.as_slice()))
        .collect()
}

/// Incoming reference count for each of `ids`, **omitting** blocks nobody
/// cites. `O(ids)` hash lookups: no disk, no workspace.
pub fn block_ref_counts(index: &WorkspaceIndex, ids: &[NodeId]) -> HashMap<NodeId, usize> {
    ids.iter()
        .filter_map(|&id| {
            let n = citing_blocks(index, id).len();
            (n > 0).then_some((id, n))
        })
        .collect()
}

/// The blocks that cite `id`, as page-backlink rows with breadcrumb.
///
/// Each citing page is read once, read-only. A citing block whose path no
/// longer resolves against the page as it is now (the index lags an edit)
/// is skipped rather than guessed at. `meta_for` maps a slug to its page
/// metadata; a slug it does not know is skipped too. Rows come back by
/// page slug, then outline order.
pub fn block_ref_backlinks(
    index: &WorkspaceIndex,
    root: &Path,
    id: NodeId,
    meta_for: impl Fn(&str) -> Option<PageMeta>,
) -> Vec<Backlink> {
    let mut by_page: BTreeMap<&str, Vec<&[usize]>> = BTreeMap::new();
    for (slug, path) in citing_blocks(index, id) {
        by_page.entry(slug).or_default().push(path);
    }
    let mut out = Vec::new();
    for (slug, paths) in by_page {
        let Some(meta) = meta_for(slug) else {
            debug!(slug, "block refs: citing page has no metadata, skipped");
            continue;
        };
        let outline = match read_page_outline_readonly(root, &meta) {
            Ok(o) => o,
            Err(e) => {
                debug!(slug, "block refs: citing page unreadable, skipped: {e}");
                continue;
            }
        };
        let source_path = page_md_path(root, &meta);
        for path in paths {
            match row_at(&outline.nodes, &meta, &source_path, path) {
                Some(row) => out.push(row),
                None => debug!(slug, ?path, "block refs: stale path, skipped"),
            }
        }
    }
    out
}

/// Walk `path` down `nodes`, collecting the ancestors, and build the row
/// for the block it ends on. `None` when any step is out of range.
fn row_at(
    nodes: &[OutlineNode],
    meta: &PageMeta,
    source_path: &Path,
    path: &[usize],
) -> Option<Backlink> {
    let mut ancestors: Vec<CrumbFrame<'_>> = Vec::new();
    let mut level = nodes;
    let (last, parents) = path.split_last()?;
    for &step in parents {
        let node = level.get(step)?;
        ancestors.push(CrumbFrame::Parsed(node));
        level = &node.children;
    }
    let node = level.get(*last)?;
    let row = backlink_from_parsed(node, meta, source_path, path, &ancestors);
    Some(match capped_subtree(node) {
        Some(children) => row.with_children(&children),
        None => row,
    })
}
