//! Pre-computed backlinks index.
//!
//! [`crate::backlinks::backlinks_for_page`] builds a one-shot index of
//! the **whole workspace** on every call (`O(blocks)`, shallow source
//! blocks only), so a client that recomputes it per page-open pays
//! that scan every time. This module builds the same result **once**
//! into an inverted index (`target key -> referencing blocks`) so a
//! page's backlinks become an `O(refs-of-the-page)` lookup, and the
//! expensive walk can run on a background thread while the UI stays
//! responsive.
//!
//! **One owner for "what does this block mention".** The rule that
//! decides whether a block references a page (`mentions_of`) and the
//! rule that decides which keys a page looks itself up under
//! (`keys_for_page`) live in `crate::backlinks_keys`, and nowhere
//! else — this module stores and traverses, it does not decide.
//! [`crate::backlinks::backlinks_for_page`] /
//! [`crate::backlinks::backlinks_for_target`] are thin lookups on top of
//! a freshly built index, so the "what counts as a mention" logic can
//! never fork between the on-demand path and the indexed path — the
//! divergence that once made self-references visible on one client and
//! not another (see the `backlinks` module doc).
//!
//! The index is a **projection** derived from the tree, never an `Op`
//! and never persisted: rebuild it from the workspace whenever the tree
//! changes, the same way the `.md` files and `WorkspaceIndex` are
//! rebuilt.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use outl_core::fractional::Fractional;
use outl_core::id::NodeId;
use outl_core::workspace::Workspace;
use tracing::warn;

mod disk;
mod graph;
mod unlinked;

pub use disk::build_backlink_index_from_disk;
use disk::walk_parsed;
pub(crate) use disk::{backlink_from_parsed, capped_subtree};
pub use unlinked::{
    build_backlink_index_from_disk_with_unlinked, build_backlink_index_with_unlinked,
};

use crate::alias_conflicts::PageClaims;
use crate::backlinks::Backlink;
use crate::backlinks_crumbs::{crumbs, CrumbFrame};
use crate::backlinks_filter::HitMentions;
use crate::backlinks_keys::{keys_for_page, mentions_of, TargetKey};
use crate::journal::page_md_path;
use crate::outline::{project_outline_node_shallow, read_page_outline, ChildrenIndex, OutlineNode};
use crate::page::{page_meta, PageMeta};
use crate::todo::split_todo;
use crate::tree::PropertiesByNode;
use crate::unlinked::{BlockRecord, UnlinkedIndex};

/// [`BacklinkIndex::for_page_split`]'s two sets.
///
/// `direct` is what the page was already showing. `namespaced` is
/// everything that reached it through a descendant and nothing else —
/// unbounded in principle, so treat it as a feed to cap, not a list to
/// render whole.
#[derive(Debug, Clone, Default)]
pub struct SplitBacklinks {
    /// Blocks naming this page outright (`[[os]]`, `#os`, a template
    /// channel).
    pub direct: Vec<Backlink>,
    /// Blocks that only mention something nested under it.
    pub namespaced: Vec<Backlink>,
}

/// One indexed referencing block: the backlink itself plus the keys it
/// is indexed under (so it can be removed from `by_key` on re-index).
/// Its page slug lives in `by_page`, not here.
#[derive(Debug, Clone)]
struct IndexedEntry {
    backlink: Backlink,
    keys: Arc<[TargetKey]>,
    /// The citing block's children, capped at [`crate::SUBTREE_MAX_DEPTH`].
    ///
    /// **Beside the `Backlink`, never inside it**, so a lookup that clones
    /// the hit (`collect_by_keys`, which runs under the workspace lock on
    /// the GUI) copies a leaf and bumps a refcount here instead of
    /// deep-copying a subtree. Callers fetch it with
    /// [`BacklinkIndex::subtree`] once the locks are gone. `None` for a
    /// leaf, and always `None` on the workspace builder (CLI / MCP),
    /// which must not materialize descendants (#179).
    subtree: Option<Arc<[OutlineNode]>>,
}

/// Inverted backlinks index.
///
/// `by_key` maps each `TargetKey` to the ids of the blocks that mention
/// it (`O(refs)` lookup). `by_page` maps a page slug to the ids of the
/// referencing blocks that live on it, so
/// [`reindex_page_from_disk`][Self::reindex_page_from_disk] can drop +
/// rebuild a single edited page's entries without rescanning the
/// workspace — the incremental update that keeps editing cheap.
/// A block mentioning a page several ways (`[[avelino]] #avelino`) has
/// one `IndexedEntry` reachable from several keys; deduping by id
/// collapses it.
///
/// `claims` is the set of names every live page answers to, built with
/// the index. A page's lookup keys are derived at query time and drop an
/// `alias::` another page already names (see [`crate::alias_conflicts()`]),
/// so the index has to carry the claims the lookup is judged against.
#[derive(Debug, Clone, Default)]
pub struct BacklinkIndex {
    by_block: HashMap<String, IndexedEntry>,
    by_key: HashMap<TargetKey, HashSet<String>>,
    by_page: HashMap<String, HashSet<String>>,
    claims: Arc<PageClaims>,
    /// `Some` only for the `_with_unlinked` builders.
    pub(crate) unlinked: Option<UnlinkedIndex>,
}

impl BacklinkIndex {
    /// Backlinks for `meta`'s page: every block that mentions it, deduped
    /// by block and returned in DFS order (within a page). Display order
    /// is still the caller's job via [`crate::sort_backlinks`].
    pub fn for_page(&self, workspace: &Workspace, meta: &PageMeta) -> Vec<Backlink> {
        self.collect_by_keys(&keys_for_page(workspace, meta, &self.claims))
    }

    /// Backlinks split by **how they reached this page**: the ones that
    /// name it, and the ones that only mention something nested under
    /// it (`#os/linux` arriving at `os`, issue 275).
    ///
    /// The split exists because the second set has no natural size. On
    /// a real workspace the page `buser` names 448 sources and collects
    /// **3,221** more through its namespace — mixing them turns a
    /// readable panel into an unreadable one and puts ~292 KB of block
    /// text (before the DTO envelope) on the IPC for every page open.
    /// Both are correct backlinks; only one is something a reader was
    /// asking for. Clients render the namespace set as its own
    /// collapsed section, and cap what they ship.
    ///
    /// A block that does both — names the page *and* mentions a
    /// descendant — belongs to `direct`, which is the stronger claim.
    pub fn for_page_split(&self, workspace: &Workspace, meta: &PageMeta) -> SplitBacklinks {
        let all = keys_for_page(workspace, meta, &self.claims);
        let (namespace_keys, direct_keys): (Vec<TargetKey>, Vec<TargetKey>) = all
            .into_iter()
            .partition(|k| matches!(k, TargetKey::Namespace(_)));
        let direct = self.collect_by_keys(&direct_keys);
        let seen: HashSet<&String> = direct.iter().map(|b| &b.block_id).collect();
        let namespaced: Vec<Backlink> = self
            .collect_by_keys(&namespace_keys)
            .into_iter()
            .filter(|b| !seen.contains(&b.block_id))
            .collect();
        SplitBacklinks { direct, namespaced }
    }

    /// Backlinks for a raw target string (a page's slug or title),
    /// matching the literal `[[target]]` and `#tag`-slug channels — the
    /// indexed equivalent of [`crate::backlinks_for_target`].
    pub fn for_target(&self, target: &str) -> Vec<Backlink> {
        self.collect_by_keys(&[
            TargetKey::Ref(target.to_string()),
            TargetKey::Tag(outl_md::slug::slugify(target)),
        ])
    }

    /// The citing block's children, capped at [`crate::SUBTREE_MAX_DEPTH`] levels:
    /// one hash lookup and a refcount bump, so it is safe to call per hit
    /// under a lock. The deep copy into a wire reply belongs **after**
    /// the locks drop (see `Backlink::with_children`).
    ///
    /// `None` for a leaf, for an unknown id, and for every hit of an
    /// index built from the workspace tree ([`build_backlink_index`]).
    pub fn subtree(&self, block_id: &str) -> Option<Arc<[OutlineNode]>> {
        self.by_block.get(block_id)?.subtree.clone()
    }

    /// What a page filter needs about `hits`, at refcount cost: the stored
    /// keys of each hit and of every node of its stored subtree (each an
    /// `Arc<[TargetKey]>` clone), plus the claims the keys are judged
    /// against. Hash lookups only, `O(hit nodes)`, so it is safe under the
    /// index lock; nothing is tokenized (invariant 15).
    ///
    /// The tree-built index has no subtree, so there a hit yields its own
    /// keys only.
    pub fn hit_mentions(&self, hits: &[Backlink]) -> HitMentions {
        let mut by_hit: HashMap<String, Vec<Arc<[TargetKey]>>> = HashMap::with_capacity(hits.len());
        for hit in hits {
            let Some(entry) = self.by_block.get(&hit.block_id) else {
                continue;
            };
            let mut keys = vec![entry.keys.clone()];
            if let Some(subtree) = &entry.subtree {
                self.collect_subtree_keys(subtree, &mut keys);
            }
            by_hit.insert(hit.block_id.clone(), keys);
        }
        HitMentions {
            claims: self.claims.clone(),
            by_hit,
        }
    }

    /// Stored keys of every indexed node under `nodes` (a node that
    /// mentions nothing was never indexed and has none).
    fn collect_subtree_keys(&self, nodes: &[OutlineNode], out: &mut Vec<Arc<[TargetKey]>>) {
        for node in nodes {
            if let Some(entry) = self.by_block.get(&node.id) {
                out.push(entry.keys.clone());
            }
            self.collect_subtree_keys(&node.children, out);
        }
    }

    /// Number of backlinks for `meta`'s page **without cloning** the
    /// list — for count-only callers like a footer chip.
    pub fn count_for_page(&self, workspace: &Workspace, meta: &PageMeta) -> usize {
        self.hit_ids(&keys_for_page(workspace, meta, &self.claims))
            .len()
    }

    /// Total number of referencing blocks across the whole workspace.
    pub fn len(&self) -> usize {
        self.by_block.len()
    }

    /// Whether the workspace has no backlinks at all.
    pub fn is_empty(&self) -> bool {
        self.by_block.is_empty()
    }

    /// Re-index a single page from its `.md` on disk: drop the page's
    /// current entries and re-add them from the fresh projection.
    ///
    /// This is the **incremental** update a client runs after editing a
    /// page — `O(one page)` of disk I/O + parse, no `Workspace`, no full
    /// rescan (the mirror of [`outl_md::index::WorkspaceIndex::patch_page`]).
    /// Rebuilding the whole index from every `.md` on every commit is
    /// what made the TUI's Esc slow. The page's `.md` must already be
    /// projected (callers do this before calling).
    pub fn reindex_page_from_disk(&mut self, meta: &PageMeta, root: &Path) {
        // The page's own names may have changed too (a new title, a page
        // that did not exist when the index was built), and an alias
        // elsewhere is shadowed or freed by that.
        Arc::make_mut(&mut self.claims).add_page(meta);
        self.remove_page(&meta.slug);
        let source_path = page_md_path(root, meta);
        let outline = match read_page_outline(root, meta) {
            Ok(o) => o,
            Err(e) => {
                warn!("backlink reindex: skipping page `{}`: {e}", meta.slug);
                self.rescan_unlinked(meta, &source_path, Vec::new());
                return;
            }
        };
        let mut path: Vec<usize> = Vec::new();
        let mut ancestors: Vec<CrumbFrame<'_>> = Vec::new();
        let mut blocks = self.unlinked.is_some().then(Vec::new);
        walk_parsed(
            &outline.nodes,
            meta,
            &source_path,
            &mut path,
            &mut ancestors,
            self,
            &mut blocks,
        );
        self.rescan_unlinked(meta, &source_path, blocks.unwrap_or_default());
    }

    /// Gather the backlinks hit by any of `keys`, deduped by block and
    /// sorted into DFS order (by `source_block_path`, so a page's blocks
    /// come back top-to-bottom before [`crate::sort_backlinks`] regroups).
    pub(crate) fn collect_by_keys(&self, keys: &[TargetKey]) -> Vec<Backlink> {
        let mut out: Vec<Backlink> = self
            .hit_ids(keys)
            .into_iter()
            .filter_map(|id| self.by_block.get(&id))
            .map(|e| e.backlink.clone())
            .collect();
        out.sort_by(|a, b| a.source_block_path.cmp(&b.source_block_path));
        out
    }

    /// Dedup'd block ids hit by any of `keys`.
    fn hit_ids(&self, keys: &[TargetKey]) -> Vec<String> {
        let mut ids: HashSet<&String> = HashSet::new();
        for k in keys {
            if let Some(set) = self.by_key.get(k) {
                ids.extend(set);
            }
        }
        ids.into_iter().cloned().collect()
    }

    /// Add one referencing block under each of its keys.
    fn insert(
        &mut self,
        backlink: Backlink,
        keys: Vec<TargetKey>,
        subtree: Option<Arc<[OutlineNode]>>,
    ) {
        let id = backlink.block_id.clone();
        let page_slug = backlink
            .source_page
            .as_ref()
            .map(|p| p.slug.clone())
            .unwrap_or_default();
        for k in &keys {
            self.by_key.entry(k.clone()).or_default().insert(id.clone());
        }
        let keys: Arc<[TargetKey]> = keys.into();
        self.by_page
            .entry(page_slug)
            .or_default()
            .insert(id.clone());
        self.by_block.insert(
            id,
            IndexedEntry {
                backlink,
                keys,
                subtree,
            },
        );
    }

    /// Remove every referencing block that lives on `page_slug`.
    fn remove_page(&mut self, page_slug: &str) {
        let Some(ids) = self.by_page.remove(page_slug) else {
            return;
        };
        for id in ids {
            let Some(entry) = self.by_block.remove(&id) else {
                continue;
            };
            for k in entry.keys.iter() {
                if let Some(set) = self.by_key.get_mut(k) {
                    set.remove(&id);
                    if set.is_empty() {
                        self.by_key.remove(k);
                    }
                }
            }
        }
    }
}

/// Build the inverted index over the whole workspace in a single DFS
/// walk. This is the `O(blocks)` pass — run it on a background thread
/// and hand the finished index to the UI (see the module doc).
pub fn build_backlink_index(workspace: &Workspace, root: &Path) -> BacklinkIndex {
    build_from_workspace(workspace, root, BacklinkIndex::default())
}

/// [`build_backlink_index`] into `index`, which says what to collect.
fn build_from_workspace(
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

/// Build a `parent -> children (in fractional order)` map in one scan
/// over the workspace, so the DFS walk + subtree projection don't pay
/// [`crate::tree::children_of`]'s per-call `O(total-nodes)` rescan
/// (which made the whole pass `O(n²)`). Whole-workspace, trash
/// included; per page use `crate::tree::children_index`, whose
/// `sort_siblings` owns the order here too — see there for why.
pub fn build_children_index(workspace: &Workspace) -> ChildrenIndex {
    let mut grouped: HashMap<NodeId, Vec<(NodeId, Fractional)>> = HashMap::new();
    for (id, parent, pos) in workspace.tree().iter_nodes() {
        grouped.entry(parent).or_default().push((id, pos.clone()));
    }
    grouped
        .into_iter()
        .map(|(parent, mut kids)| {
            crate::tree::sort_siblings(&mut kids);
            (parent, kids.into_iter().map(|(id, _)| id).collect())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::append_block;
    use crate::page::{open_journal, open_or_create, PageKind};
    use chrono::NaiveDate;
    use outl_core::hlc::HlcGenerator;
    use outl_core::id::ActorId;

    fn ws() -> (Workspace, HlcGenerator) {
        let actor = ActorId::new();
        (
            Workspace::open_in_memory(actor).unwrap(),
            HlcGenerator::new(actor),
        )
    }

    fn root() -> &'static Path {
        Path::new("/tmp/outl-test")
    }

    #[test]
    fn index_lookup_matches_slug_refs() {
        let (mut w, hlc) = ws();
        let avelino = open_or_create(&mut w, &hlc, "avelino", "Avelino", PageKind::Page).unwrap();
        let meta = page_meta(&w, avelino).unwrap();
        let day =
            open_journal(&mut w, &hlc, NaiveDate::from_ymd_opt(2026, 7, 20).unwrap()).unwrap();
        let m = append_block(&mut w, &hlc, Some(day), Some("ping [[avelino]]")).unwrap();

        let index = build_backlink_index(&w, root());
        let links = index.for_page(&w, &meta);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].block_id, m.to_string());
    }

    #[test]
    fn one_index_serves_many_pages() {
        // The whole point: build once, look up each page cheaply.
        let (mut w, hlc) = ws();
        let a = open_or_create(&mut w, &hlc, "a", "a", PageKind::Page).unwrap();
        let b = open_or_create(&mut w, &hlc, "b", "b", PageKind::Page).unwrap();
        let day =
            open_journal(&mut w, &hlc, NaiveDate::from_ymd_opt(2026, 7, 20).unwrap()).unwrap();
        append_block(&mut w, &hlc, Some(day), Some("see [[a]]")).unwrap();
        append_block(&mut w, &hlc, Some(day), Some("and [[b]] too")).unwrap();

        let index = build_backlink_index(&w, root());
        assert_eq!(index.for_page(&w, &page_meta(&w, a).unwrap()).len(), 1);
        assert_eq!(index.for_page(&w, &page_meta(&w, b).unwrap()).len(), 1);
    }

    #[test]
    fn index_matches_the_on_demand_path() {
        // Equivalence net: the indexed lookup returns the same blocks
        // (as a set) the direct walk does, across ref + tag + title.
        let (mut w, hlc) = ws();
        let avelino = open_or_create(&mut w, &hlc, "avelino", "Avelino", PageKind::Page).unwrap();
        let meta = page_meta(&w, avelino).unwrap();
        let day =
            open_journal(&mut w, &hlc, NaiveDate::from_ymd_opt(2026, 7, 20).unwrap()).unwrap();
        append_block(&mut w, &hlc, Some(day), Some("[[avelino]] a")).unwrap();
        append_block(&mut w, &hlc, Some(day), Some("#Avelino b")).unwrap();
        append_block(&mut w, &hlc, Some(day), Some("[[Avelino]] c")).unwrap();
        append_block(&mut w, &hlc, Some(day), Some("nothing here")).unwrap();

        let direct = crate::backlinks::backlinks_for_page(&w, root(), &meta);
        let indexed = build_backlink_index(&w, root()).for_page(&w, &meta);

        let ids = |v: &[Backlink]| {
            let mut s: Vec<String> = v.iter().map(|b| b.block_id.clone()).collect();
            s.sort();
            s
        };
        assert_eq!(ids(&direct), ids(&indexed));
        assert_eq!(indexed.len(), 3);
    }

    #[test]
    fn dedups_block_matched_by_slug_and_title() {
        let (mut w, hlc) = ws();
        let p = open_or_create(&mut w, &hlc, "avelino", "Avelino", PageKind::Page).unwrap();
        let meta = page_meta(&w, p).unwrap();
        let day =
            open_journal(&mut w, &hlc, NaiveDate::from_ymd_opt(2026, 7, 20).unwrap()).unwrap();
        let m = append_block(&mut w, &hlc, Some(day), Some("[[avelino]] aka [[Avelino]]")).unwrap();

        let links = build_backlink_index(&w, root()).for_page(&w, &meta);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].block_id, m.to_string());
    }

    #[test]
    fn empty_workspace_has_empty_index() {
        let (w, _hlc) = ws();
        let index = build_backlink_index(&w, root());
        assert!(index.is_empty());
    }
}
