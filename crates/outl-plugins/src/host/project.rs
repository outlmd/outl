//! Read-only projections of the workspace into the shapes the JS side sees.
//!
//! The engine never holds a `Workspace`. Each turn the host hands it a
//! [`ReadModel`] (blocks + pages + templates), and an `onOp` sweep hands it one
//! [`LogOpView`] per applied op. This module is that translation and nothing
//! else — no mutation, no engine call, no permission check — so the shapes the
//! plugin API promises have exactly one producer.
//!
//! Two of those promises are easy to re-derive slightly differently elsewhere
//! and are pinned here on purpose: page nodes are *not* blocks (a plugin
//! operates on blocks), and a block whose parent is a page reports `parent:
//! null` rather than the page's id, so "no addressable parent block" is one
//! value instead of one per caller's guess.

use std::collections::{BTreeMap, HashMap, HashSet};

use outl_actions::page;
use outl_actions::template as tpl_actions;
use outl_actions::todo::{split_todo, TodoState};
use outl_core::id::NodeId;
use outl_core::op::{LogOp, Op};
use outl_core::property::PropValue;
use outl_core::workspace::Workspace;

use crate::model::{BlockView, LogOpView, PageView, ReadModel, TemplateView};

/// The read model plus the page roots it was built from.
pub(super) struct Projection {
    /// What the JS side queries this turn.
    pub read_model: ReadModel,
    /// Which node each slug resolved to when the snapshot was taken, picked
    /// by the same rule `page::find_by_slug` uses. The apply side compares it
    /// with the live tree to tell a page the plugin saw from one that was
    /// renamed, deleted or replaced while it ran.
    pub page_ids: HashMap<String, NodeId>,
}

/// Build the read-only snapshot the JS side queries this turn.
#[cfg(test)]
pub(super) fn build_read_model(workspace: &Workspace) -> ReadModel {
    build_projection(workspace).read_model
}

/// [`build_read_model`] plus the slug → page root map the apply side needs.
pub(super) fn build_projection(workspace: &Workspace) -> Projection {
    // One pass over the property map the tree already holds, grouped by node.
    // A per-node `properties_of` would filter the whole map once per block.
    let mut props = props_by_node(workspace);
    let metas = page::list_all(workspace);
    let mut roots: HashMap<&str, Vec<NodeId>> = HashMap::new();
    for m in &metas {
        if let Some(id) = parse_id(&m.id) {
            roots.entry(m.slug.as_str()).or_default().push(id);
        }
    }
    let page_ids: HashMap<String, NodeId> = roots
        .into_iter()
        .filter_map(|(slug, ids)| {
            page::canonical_root_for_slug(slug, ids).map(|id| (slug.to_string(), id))
        })
        .collect();
    let pages: Vec<PageView> = metas
        .into_iter()
        .map(|m| PageView {
            props: parse_id(&m.id)
                .and_then(|id| props.remove(&id))
                .unwrap_or_default(),
            slug: m.slug,
            title: m.title,
            kind: m.kind.as_str().to_string(),
        })
        .collect();

    let templates: Vec<TemplateView> = tpl_actions::list_templates(workspace)
        .into_iter()
        .map(|t| TemplateView {
            name: t.name,
            slug: t.slug,
            params: t.params,
        })
        .collect();

    let mut slugs = PageSlugs::default();
    let mut blocks = Vec::new();
    for (node, parent, _pos) in workspace.tree().iter_nodes() {
        if node == NodeId::root() || node == NodeId::trash() {
            continue;
        }
        // Skip page nodes themselves — plugins operate on blocks, not pages.
        if is_page_node(workspace, node) {
            continue;
        }
        let Some(raw) = workspace.block_text(node) else {
            continue;
        };
        let (todo, body) = split_todo(&raw);
        // A block whose parent is the page root (or root/trash) is top-level:
        // report `null` so the plugin sees "no addressable parent block".
        let parent_id = if parent == NodeId::root()
            || parent == NodeId::trash()
            || slugs.is_page(workspace, parent)
        {
            None
        } else {
            Some(parent.to_string())
        };
        blocks.push(BlockView {
            id: node.to_string(),
            text: body.to_string(),
            todo: todo.map(|t| t.as_str().to_string()),
            parent: parent_id,
            page: slugs.slug_above(workspace, parent).unwrap_or_default(),
            props: props.remove(&node).unwrap_or_default(),
        });
    }
    Projection {
        read_model: ReadModel {
            blocks,
            pages,
            templates,
            op: None,
            today: today_slug(),
        },
        page_ids,
    }
}

/// Whether `node` is a page root (carries the `page-slug` property).
///
/// The same test `page::page_meta(..).is_some()` ends in, without building
/// the title and icon nobody asked for.
pub(super) fn is_page_node(workspace: &Workspace, node: NodeId) -> bool {
    page_slug_prop(workspace, node).is_some()
}

fn page_slug_prop(workspace: &Workspace, node: NodeId) -> Option<String> {
    match workspace.tree().property(node, page::SLUG_KEY)? {
        PropValue::Text(s) => Some(s.clone()),
        _ => None,
    }
}

/// Memo for "which page is this node under", so projecting every block costs
/// O(nodes) instead of O(nodes × depth × page-meta).
///
/// Keyed by the **parent**: all of a page's blocks share a handful of parents,
/// and every ancestor on the way up is answered once.
#[derive(Default)]
struct PageSlugs {
    is_page: HashMap<NodeId, bool>,
    slug_above: HashMap<NodeId, Option<String>>,
}

impl PageSlugs {
    fn is_page(&mut self, workspace: &Workspace, node: NodeId) -> bool {
        *self
            .is_page
            .entry(node)
            .or_insert_with(|| is_page_node(workspace, node))
    }

    /// Slug of the first page at or above `start`, `None` when the climb
    /// reaches the root (or the trash) without meeting one. What
    /// [`page_slug_of`] answers for the child of `start`.
    fn slug_above(&mut self, workspace: &Workspace, start: NodeId) -> Option<String> {
        let mut chain = Vec::new();
        let mut cur = start;
        let found = loop {
            if let Some(known) = self.slug_above.get(&cur) {
                break known.clone();
            }
            chain.push(cur);
            if let Some(slug) = page_slug_prop(workspace, cur) {
                break Some(slug);
            }
            if cur == NodeId::root() {
                break None;
            }
            match workspace.tree().parent(cur) {
                Some(parent) => cur = parent,
                None => break None,
            }
        };
        for node in chain {
            self.slug_above.insert(node, found.clone());
        }
        found
    }
}

/// Today's journal slug, from the one owner the clients use (`clock::today`
/// honours `[calendar] timezone`, `dates::journal_slug` spells the slug).
pub(super) fn today_slug() -> String {
    outl_actions::dates::journal_slug(outl_actions::clock::today())
}

/// Every non-reserved, non-structured property, grouped by node.
pub(super) fn props_by_node(workspace: &Workspace) -> HashMap<NodeId, BTreeMap<String, String>> {
    let mut out: HashMap<NodeId, BTreeMap<String, String>> = HashMap::new();
    for (node, key, value) in workspace.tree().iter_properties() {
        if let Some(text) = super::props::snapshot_value(key, value) {
            out.entry(node).or_default().insert(key.to_string(), text);
        }
    }
    out
}

/// Climb parents until one is a page; return its slug.
pub(super) fn page_slug_of(workspace: &Workspace, node: NodeId) -> Option<String> {
    let mut cur = node;
    loop {
        let parent = workspace.tree().parent(cur)?;
        if let Some(meta) = page::page_meta(workspace, parent) {
            return Some(meta.slug);
        }
        if parent == NodeId::root() {
            return None;
        }
        cur = parent;
    }
}

/// Project an applied [`LogOp`] to the stable JS shape.
pub(super) fn project_op(workspace: &Workspace, lo: &LogOp) -> Option<LogOpView> {
    let mk = |kind: &str, node: NodeId| LogOpView {
        kind: kind.to_string(),
        node: node.to_string(),
        text: None,
        todo: None,
    };
    Some(match &lo.op {
        Op::Create { node, .. } => mk("Create", *node),
        Op::Move { node, .. } => mk("Move", *node),
        Op::SetProp { node, .. } => mk("SetProp", *node),
        Op::SetCollapsed { node, .. } => mk("SetCollapsed", *node),
        Op::SnoozeRemind { node, .. } => mk("SnoozeRemind", *node),
        Op::Edit { node, .. } => {
            let raw = workspace.block_text(*node).unwrap_or_default();
            let (todo, body) = split_todo(&raw);
            LogOpView {
                kind: "Edit".to_string(),
                node: node.to_string(),
                text: Some(body.to_string()),
                todo: todo.map(|t: TodoState| t.as_str().to_string()),
            }
        }
    })
}

fn parse_id(s: &str) -> Option<NodeId> {
    s.parse::<ulid::Ulid>().ok().map(NodeId)
}

/// One page, projected for a page view: its own shape plus every block under
/// it. Scoped to the page's subtree so opening a view never pays for the whole
/// graph (root `CLAUDE.md` invariant 15).
pub(super) struct PageSnapshot {
    /// The page's `type::` value, if it has one.
    pub page_type: Option<String>,
    /// The `page` argument handed to the plugin's view function.
    pub json: serde_json::Value,
}

/// Project `slug` for a view, or `None` when there is no such page.
pub(super) fn project_page(workspace: &Workspace, slug: &str) -> Option<PageSnapshot> {
    let root = page::find_by_slug(workspace, slug)?;
    let meta = page::page_meta(workspace, root)?;
    let mut ids = vec![root];
    outl_actions::tree::walk_subtree(workspace, root, |id| {
        ids.push(id);
        true
    });
    let wanted: HashSet<NodeId> = ids.iter().copied().collect();
    let mut props: HashMap<NodeId, BTreeMap<String, String>> = HashMap::new();
    for (node, key, value) in workspace.tree().iter_properties() {
        if !wanted.contains(&node) {
            continue;
        }
        if let Some(text) = super::props::snapshot_value(key, value) {
            props.entry(node).or_default().insert(key.to_string(), text);
        }
    }
    let page_props = props.remove(&root).unwrap_or_default();
    let page_type = page_props
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("type"))
        .map(|(_, v)| v.trim().to_lowercase())
        .filter(|v| !v.is_empty());
    let blocks: Vec<BlockView> = ids
        .iter()
        .skip(1)
        .filter_map(|&id| {
            let raw = workspace.block_text(id)?;
            let (todo, body) = split_todo(&raw);
            let parent = workspace.tree().parent(id).filter(|p| *p != root);
            Some(BlockView {
                id: id.to_string(),
                text: body.to_string(),
                todo: todo.map(|t| t.as_str().to_string()),
                parent: parent.map(|p| p.to_string()),
                page: meta.slug.clone(),
                props: props.remove(&id).unwrap_or_default(),
            })
        })
        .collect();
    let view = PageView {
        slug: meta.slug.clone(),
        title: meta.title.clone(),
        kind: meta.kind.as_str().to_string(),
        props: page_props,
    };
    let mut json = serde_json::to_value(&view).ok()?;
    json["blocks"] = serde_json::to_value(&blocks).ok()?;
    Some(PageSnapshot { page_type, json })
}
