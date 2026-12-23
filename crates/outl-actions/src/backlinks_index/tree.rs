//! The workspace-tree builder (CLI and MCP). The from-disk twin is
//! `disk.rs`; `backlinks_index.rs` owns the index both feed.

use std::path::Path;
use std::sync::Arc;

use outl_core::id::NodeId;
use outl_core::workspace::Workspace;

use super::page_props::insert_page_props;
use super::{build_children_index, BacklinkIndex};
use crate::alias_conflicts::PageClaims;
use crate::backlinks::Backlink;
use crate::backlinks_crumbs::{crumbs, CrumbFrame};
use crate::backlinks_keys::mentions_of;
use crate::journal::page_md_path;
use crate::outline::{project_outline_node_shallow, ChildrenIndex};
use crate::page::{page_meta, PageMeta};
use crate::todo::split_todo;
use crate::tree::PropertiesByNode;
use crate::unlinked::BlockRecord;

/// [`build_backlink_index`] into `index`, which says what to collect.
pub(super) fn build_from_workspace(
    workspace: &Workspace,
    root: &Path,
    mut index: BacklinkIndex,
) -> BacklinkIndex {
    let children = build_children_index(workspace);
    let Some(pages) = children.get(&NodeId::root()) else {
        return index;
    };
    let metas: Vec<(NodeId, PageMeta)> = pages
        .iter()
        .filter_map(|&id| page_meta(workspace, id).map(|meta| (id, meta)))
        .collect();
    index.claims = Arc::new(PageClaims::from_metas(metas.iter().map(|(_, m)| m)));
    // One pass over the property map for the whole walk. `walk_page`
    // projects every referencing block, and reading the map per block
    // made this `O(refs × properties)` — see
    // `crate::outline::workspace_properties`, and root `CLAUDE.md`
    // invariant 15. Workspace-scoped here because the walk is.
    let properties = crate::outline::workspace_properties(workspace);
    for (page_id, meta) in &metas {
        let page_id = *page_id;
        let source_path = page_md_path(root, meta);
        let mut path: Vec<usize> = Vec::new();
        let mut ancestors: Vec<CrumbFrame<'_>> = Vec::new();
        let mut blocks = index.unlinked.is_some().then(Vec::new);
        // Page roots are in the grouped map already; no second scan.
        let page_props = properties.get(&page_id).map_or(&[][..], Vec::as_slice);
        insert_page_props(&mut index, meta, &source_path, page_props);
        walk_page(
            workspace,
            page_id,
            meta,
            &source_path,
            &mut path,
            &mut ancestors,
            &children,
            &properties,
            &mut index,
            &mut blocks,
        );
        if let (Some(unlinked), Some(blocks)) = (index.unlinked.as_mut(), blocks) {
            unlinked.insert_page(meta, source_path, blocks);
        }
    }
    index
}

/// DFS a page's blocks, adding every mentioning block to `index` under
/// each of its keys. Mirrors the old `walk_inside_page`, but emits by
/// [`mentions_of`] instead of a single-target matcher.
#[allow(clippy::too_many_arguments)]
fn walk_page(
    workspace: &Workspace,
    parent: NodeId,
    meta: &PageMeta,
    source_path: &Path,
    path: &mut Vec<usize>,
    ancestors: &mut Vec<CrumbFrame<'static>>,
    children: &ChildrenIndex,
    properties: &PropertiesByNode,
    index: &mut BacklinkIndex,
    blocks: &mut Option<Vec<BlockRecord>>,
) {
    let Some(kids) = children.get(&parent) else {
        return;
    };
    for (idx, child_id) in kids.iter().copied().enumerate() {
        path.push(idx);
        let text = workspace.block_text(child_id).unwrap_or_default();
        let (todo, body) = split_todo(&text);
        let props = properties.get(&child_id).map_or(&[][..], Vec::as_slice);
        let keys = mentions_of(&text, props);
        if let Some(blocks) = blocks.as_mut() {
            blocks.push(BlockRecord {
                id: child_id.to_string(),
                body: body.to_string(),
                todo,
                collapsed: workspace.tree().is_collapsed(child_id),
                properties: props.to_vec(),
                path: path.clone(),
            });
        }
        if !keys.is_empty() {
            // Shallow leaf only — never materialize the subtree here.
            // Descending every referencing block's children (tokenize +
            // props per node) across the whole workspace, under the
            // workspace lock, is what froze input. Clients render the row
            // from `source_block.tokens`; the subtree isn't needed.
            let source_block = project_outline_node_shallow(workspace, child_id, properties);
            index.insert(
                Backlink {
                    block_id: child_id.to_string(),
                    block_text: body.to_string(),
                    todo,
                    source_page: Some(meta.clone()),
                    source_block,
                    source_block_path: path.clone(),
                    ancestors: crumbs(ancestors),
                    source_path: Some(source_path.to_path_buf()),
                },
                keys,
                None,
            );
        }
        ancestors.push(CrumbFrame::Tree {
            id: child_id.to_string(),
            text: body.to_string(),
        });
        walk_page(
            workspace,
            child_id,
            meta,
            source_path,
            path,
            ancestors,
            children,
            properties,
            index,
            blocks,
        );
        ancestors.pop();
        path.pop();
    }
}
