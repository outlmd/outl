//! How deep a borrowed subtree is carried: the cap, and the two ways to
//! apply it. Split out of `outline.rs`, which is the projection itself.

use outl_core::id::NodeId;

use crate::outline::OutlineNode;

/// How many levels of a borrowed subtree a client ever draws: an embed
/// (`!((blk-XXXXXX))`) and a backlink row's children alike. Mirrored by
/// the frontend's `EmbeddedSubtree` `MAX_DEPTH` and the TUI's
/// `EMBED_MAX_DEPTH`, so shipping a deeper level is pure IPC weight.
/// Keep the three in step; this is the Rust owner.
pub const SUBTREE_MAX_DEPTH: usize = 4;

/// Drop the levels of `nodes` the client will not render. `nodes` is
/// level 1; once `depth_left` hits 1 the current level keeps its text
/// but loses its children.
pub fn truncate_children_depth(nodes: &mut [OutlineNode], depth_left: usize) {
    if depth_left <= 1 {
        for node in nodes {
            node.children.clear();
        }
        return;
    }
    for node in nodes {
        truncate_children_depth(&mut node.children, depth_left - 1);
    }
}

/// Deep-copy `nodes` down to `depth_left` levels, **never copying the
/// levels it would drop**. Equivalent to `clone` + [`truncate_children_depth`]
/// without paying for the clone of the part that is thrown away, which on
/// a hub block is most of it.
pub fn clone_capped(nodes: &[OutlineNode], depth_left: usize) -> Vec<OutlineNode> {
    nodes
        .iter()
        .map(|n| OutlineNode {
            id: n.id.clone(),
            text: n.text.clone(),
            todo: n.todo,
            collapsed: n.collapsed,
            properties: n.properties.clone(),
            property_tokens: n.property_tokens.clone(),
            tokens: n.tokens.clone(),
            table: n.table.clone(),
            children: if depth_left <= 1 {
                Vec::new()
            } else {
                clone_capped(&n.children, depth_left - 1)
            },
        })
        .collect()
}

/// Enumerate every DFS path *inside* an [`OutlineNode`] (treated as
/// a self-contained subtree). The first entry is always `vec![]`
/// (the root itself); subsequent entries descend into children in
/// order.
///
/// Used by the TUI's inline backlinks panel so `j`/`k` can step
/// through a referencing block and its descendants without rebuilding
/// the index. Lives here (rather than in `outl-md`) so any future
/// client that consumes [`Backlink::source_block`][crate::Backlink::source_block]
/// can navigate its subtree with the same helper.
pub fn flatten_subtree_paths(root: &OutlineNode) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    out.push(stack.clone());
    walk_subtree(root, &mut stack, &mut out);
    out
}

fn walk_subtree(node: &OutlineNode, stack: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
    for (i, child) in node.children.iter().enumerate() {
        stack.push(i);
        out.push(stack.clone());
        walk_subtree(child, stack, out);
        stack.pop();
    }
}

/// Resolve a block's [`NodeId`] to its flat DFS index inside an
/// outline forest.
///
/// The ordering matches what `outl_exec::run_block_at_index` expects:
/// it parses the page's `.md`, walks `ParsedPage.blocks` in DFS, and
/// addresses the target block by its position in that walk. The
/// outline projected from the workspace tree (via [`crate::project_outline`])
/// preserves the same order, so the two agree **only while the `.md`
/// and the op log are reconciled** — which is not automatic. A GUI
/// commit queues the projection rather than writing it, peer ops reach
/// the tree with the file untouched, and invariant 8 can refuse the
/// write. A caller resolving this index against a file must reconcile
/// first; [`crate::exec`] does.
///
/// Returns `None` when the id isn't in the outline (foreign page,
/// stale call, deleted block). Callers should surface that as a soft
/// error rather than panic — it's the canonical "outline drifted, try
/// again" signal.
///
/// Used by `outl_actions::exec::run_code_block` and by the Tauri
/// adapter shims in mobile + desktop that translate a block-id click
/// into a runtime invocation.
pub fn flat_index_for_block(outline: &[OutlineNode], target: NodeId) -> Option<usize> {
    let target_str = target.to_string();
    fn walk(nodes: &[OutlineNode], target: &str, counter: &mut usize) -> Option<usize> {
        for n in nodes {
            if n.id == target {
                return Some(*counter);
            }
            *counter += 1;
            if let Some(hit) = walk(&n.children, target, counter) {
                return Some(hit);
            }
        }
        None
    }
    let mut counter = 0usize;
    walk(outline, &target_str, &mut counter)
}
