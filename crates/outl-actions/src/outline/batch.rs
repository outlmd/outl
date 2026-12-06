//! Project several pages in one go.
//!
//! [`project_outline`](super::project_outline) pays a children scan per
//! level of depth and a pass over the whole property map, per page.
//! Asked five times for five days, that is the same global scan five
//! times over, with the workspace lock held. [`project_outlines`] pays
//! each **once** for the whole batch: one `iter_nodes` pass, one
//! `iter_properties` pass, then a lookup per row. The row itself is
//! still built by [`project_outline_node_shallow`], so what a projected
//! block *is* has one owner.

use std::collections::{HashMap, HashSet};

use outl_core::fractional::Fractional;
use outl_core::id::NodeId;
use outl_core::workspace::Workspace;

use super::{project_outline_node_shallow, prop_value_to_string, OutlineNode};
use crate::scan_count::{note_node_scan, note_property_scan};
use crate::tree::{
    group_properties_of, sort_siblings, subtree_ids, ChildrenIndex, PropertiesByNode,
};

/// One page of a [`project_outlines_with_page_props`] batch.
#[derive(Default)]
pub struct ProjectedPage {
    /// The rows the cap kept, depth-first.
    pub rows: Vec<OutlineNode>,
    /// Visible rows left out by the cap.
    pub hidden: usize,
    /// The page's own user-facing properties, same rule and order as
    /// [`crate::property::page_properties`] but read from the batch's
    /// single grouped pass instead of a scan per page.
    pub page_properties: Vec<(String, String)>,
}

/// Project each of `parents`' subtrees, keeping at most `max_rows` rows
/// per page (depth-first, so a cut lands at the bottom of the page) and
/// reporting how many rows were left out.
///
/// A parent that is not in the tree comes back `(vec![], 0)`.
pub fn project_outlines(
    workspace: &Workspace,
    parents: &[NodeId],
    max_rows: usize,
) -> HashMap<NodeId, (Vec<OutlineNode>, usize)> {
    project_outlines_with_page_props(workspace, parents, max_rows)
        .into_iter()
        .map(|(id, page)| (id, (page.rows, page.hidden)))
        .collect()
}

/// [`project_outlines`] plus each page's own properties, off the same
/// single property pass (`parents` are part of the grouped ids).
///
/// A block folded in the page is emitted without children and costs one
/// row of budget: a preview does not draw what is folded, so spending
/// the cap (or the "show N more" count) on it would hide rows the
/// reader can actually see.
pub fn project_outlines_with_page_props(
    workspace: &Workspace,
    parents: &[NodeId],
    max_rows: usize,
) -> HashMap<NodeId, ProjectedPage> {
    let index = subtrees_index(workspace, parents);
    let mut ids: Vec<NodeId> = parents
        .iter()
        .flat_map(|&parent| subtree_ids(&index, parent))
        .collect();
    ids.sort_unstable();
    ids.dedup();
    note_property_scan();
    let properties = group_properties_of(workspace, &ids, |v| Some(prop_value_to_string(v)));

    parents
        .iter()
        .map(|&parent| {
            let visible = visible_rows(workspace, &index, parent);
            let mut budget = max_rows;
            let rows = project_capped(workspace, parent, &index, &properties, &mut budget);
            let page_properties = properties
                .get(&parent)
                .map(|props| {
                    props
                        .iter()
                        .filter(|(k, _)| !crate::tree::is_page_model_key(k))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            let page = ProjectedPage {
                rows,
                hidden: visible.saturating_sub(max_rows.min(visible)),
                page_properties,
            };
            (parent, page)
        })
        .collect()
}

/// Rows a preview can draw under `parent`: every descendant, except
/// those under a folded block.
fn visible_rows(workspace: &Workspace, index: &ChildrenIndex, parent: NodeId) -> usize {
    index
        .get(&parent)
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .map(|&child| {
            1 + if workspace.tree().is_collapsed(child) {
                0
            } else {
                visible_rows(workspace, index, child)
            }
        })
        .sum()
}

fn project_capped(
    workspace: &Workspace,
    parent: NodeId,
    index: &ChildrenIndex,
    properties: &PropertiesByNode,
    budget: &mut usize,
) -> Vec<OutlineNode> {
    let mut rows = Vec::new();
    for &child in index.get(&parent).map(Vec::as_slice).unwrap_or(&[]) {
        if *budget == 0 {
            break;
        }
        *budget -= 1;
        let mut node = project_outline_node_shallow(workspace, child, properties);
        if !node.collapsed {
            node.children = project_capped(workspace, child, index, properties, budget);
        }
        rows.push(node);
    }
    rows
}

/// `parent -> children` in canonical sibling order for the subtrees of
/// `roots`, off **one** `iter_nodes` pass.
///
/// The pass groups by parent holding `&Fractional` references only;
/// positions are cloned and sorted for the nodes the walk actually
/// reaches, so the cost beyond the scan scales with the pages, not with
/// the workspace.
fn subtrees_index(workspace: &Workspace, roots: &[NodeId]) -> ChildrenIndex {
    note_node_scan();
    let mut by_parent: HashMap<NodeId, Vec<(NodeId, &Fractional)>> = HashMap::new();
    for (id, parent, position) in workspace.tree().iter_nodes() {
        by_parent.entry(parent).or_default().push((id, position));
    }

    let mut index = ChildrenIndex::new();
    let mut seen: HashSet<NodeId> = HashSet::new();
    let mut stack: Vec<NodeId> = roots.to_vec();
    while let Some(node) = stack.pop() {
        if !seen.insert(node) {
            continue;
        }
        let Some(kids) = by_parent.get(&node) else {
            continue;
        };
        let mut rows: Vec<(NodeId, Fractional)> =
            kids.iter().map(|&(id, pos)| (id, pos.clone())).collect();
        sort_siblings(&mut rows);
        let ids: Vec<NodeId> = rows.into_iter().map(|(id, _)| id).collect();
        stack.extend_from_slice(&ids);
        index.insert(node, ids);
    }
    index
}

#[cfg(test)]
mod tests;
