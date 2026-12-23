//! Resolving a page's backlinks without freezing the WebView.
//!
//! Split out of `commands::page` because it is not page navigation —
//! it is a concurrency problem with a specific, expensive history, and
//! every line of it is load-bearing: the three phases exist to keep an
//! `O(blocks)` walk off both the IPC thread and the workspace lock
//! (#179), and the lock order is an ABBA deadlock the moment it is
//! taken the other way round.
//!
//! The reply also carries the page's nested-pages rows (issue #275),
//! derived from the page list phase 1 already read — see
//! [`finish_lookup`].
//!
//! ## The filter (#685) and the synced view (RFC 0683)
//!
//! The reply is narrowed by the page's stored filter inside
//! [`shape_reply`], **before** the sort and before the subtree budget, so
//! a row the filter removes never spends [`SUBTREE_NODE_BUDGET`]. Only the
//! direct backlinks are filtered; the namespace set is not.
//!
//! The filter and the order are workspace values (`outl_actions::view_prefs`),
//! so phase 1 reads them under the lock it already takes, as two hash
//! lookups. A request that **writes** one ([`ReplyWrite`]) does it in phase
//! 1 too, through [`super::view_prefs`], and announces right after the op
//! is appended, before the index is touched: after a peer reload the index
//! is cold and the rebuild is `O(blocks)`, which is no reason for the other
//! device to wait for its notice. Every write precedes
//! [`super::backlink_index_slot`], so the lock order workspace -> index is untouched.
//!
//! **Ordering.** A filter write is a compare-and-set under the workspace
//! lock with the reconcile outside it, so a concurrent set re-reconciles
//! instead of overwriting. The client still drops out-of-order replies.
//!
//! Page facts come from the index's stored keys, gathered under the lock
//! at refcount cost, and only when the filter has a page clause
//! (`want_mentions`). The facets command is the other consumer of those
//! facts and runs only while the popover is open.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use outl_actions::{
    apply_backlink_filter, backlink_facets, find_by_slug, list_pages, namespace_descendants,
    page_meta as page_meta_action, sort_backlinks, BacklinkFacet, BacklinkFilter, BacklinkIndex,
    FilterScope, HitMentions, OutlineNode, PageMeta, SyncTransport,
};
use outl_core::hlc::HlcGenerator;
use outl_core::workspace::Workspace;
use parking_lot::Mutex;
use tracing::debug;

use crate::commit::announce_view_state;
use crate::helpers::parse_node_id;
use crate::host::AppHost;
use crate::offload;
use crate::projection::ProjectionBarrier;
use crate::state::{BacklinksReply, ERR_LOADING};

use super::backlink_index_slot::{with_backlink_index, IndexNeed};
use super::subtree_budget::{node_count, SubtreeBudget};
use super::view_prefs::{self, Phase1, ReplyWrite};

/// The one entry for `page_backlinks`, `set_backlinks_order` and
/// `set_backlinks_filter`: gather what the host holds and compute the reply.
/// `write` is applied first.
pub(crate) async fn backlinks_reply<S: AppHost>(
    state: &S,
    slug: String,
    write: Option<ReplyWrite>,
) -> Result<BacklinksReply, String> {
    let root = state.storage_root()?;
    let workspace = state.workspace_arc();
    let index = state.backlink_index();
    let barrier = state.projection_writer().map(|w| w.barrier());
    // A clone shares the generator's state, so it cannot mint a duplicate HLC.
    let hlc = state.hlc().clone();
    let transport = state.sync_transport();
    compute_backlinks_offloaded(workspace, index, barrier, root, slug, hlc, transport, write).await
}

/// Resolve a page's backlinks off the Tauri IPC/main thread, from the
/// pre-computed index (built lazily from the `.md` projection on disk).
///
/// Three phases, none of which materialize the workspace: (1) a brief
/// workspace lock to read the page list + this page's meta + its synced
/// filter and order (`list_pages` reads page roots only, never block
/// text); (2) an `O(blocks)` index rebuild **from disk** when the slot is
/// stale, holding no lock and touching no `Workspace` — reading block text
/// through `Workspace::block_text` here would force a lazy-boot vault
/// (#179) to materialize the whole thing, the "opening the journal /
/// pressing Esc freezes for seconds" bug (crash backtrace `page_backlinks
/// → backlinks_for_page → block_text → materialize_text_from_log` on
/// `com.apple.main-thread`); (3) an `O(refs)` lookup under a brief lock.
/// Run off the IPC thread so the WebView stays responsive; the panel
/// fills in a beat later.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn compute_backlinks_offloaded(
    workspace: Arc<Mutex<Option<Workspace>>>,
    index: Option<Arc<Mutex<Option<BacklinkIndex>>>>,
    barrier: Option<ProjectionBarrier>,
    root: PathBuf,
    slug: String,
    hlc: HlcGenerator,
    transport: Option<Arc<dyn SyncTransport>>,
    write: Option<ReplyWrite>,
) -> Result<BacklinksReply, String> {
    // The command this module's shape was first proven by, now routed
    // through the shared owner of that shape (`crate::offload`) so there
    // is one `spawn_blocking` call site and one join-error wording. The
    // lock dance in `with_backlink_index` stays hand-rolled on purpose:
    // its retry loop `continue`s out of the locked region, which
    // `offload::locked` cannot express, and every line of it is
    // load-bearing.
    offload::run("page_backlinks", move || {
        let phase1 = match write {
            None => view_prefs::read(&workspace, &slug)?,
            Some(ReplyWrite::Filter { base, next }) => {
                view_prefs::write_filter(&workspace, &hlc, &slug, base, next)?
            }
            Some(ReplyWrite::Order(order)) => {
                view_prefs::write_order(&workspace, &hlc, &slug, order)?
            }
        };
        if phase1.wrote {
            announce_view_state(transport.as_deref(), &hlc);
        }
        let Phase1 {
            meta,
            metas,
            filter,
            order,
            ..
        } = phase1;
        // `config.toml` is only the default for a workspace that never set
        // an order, so it is read on that branch alone.
        let backlinks_order = order.unwrap_or_else(|| outl_config::load().display.backlinks_order);
        let want_mentions = filter.has_page_clause();
        // Phases 2 and 3: the shared warm-index dance. `shape_reply` runs
        // after it returns, so every lock is already dropped.
        let looked = with_backlink_index(
            &workspace,
            index.as_deref(),
            barrier.as_ref(),
            &root,
            &metas,
            IndexNeed::Linked,
            |idx, ws| look_up(idx, ws, &meta, want_mentions),
        )?;
        Ok(shape_reply(looked, &meta, &metas, backlinks_order, filter))
    })
    .await
}

/// Candidate pages for the filter popover, counted over the **unfiltered**
/// direct hits. Only the popover asks (invariant 15): this is `O(hits)`
/// and nobody looks at the answer until it opens.
pub(crate) async fn compute_backlink_facets_offloaded(
    workspace: Arc<Mutex<Option<Workspace>>>,
    index: Option<Arc<Mutex<Option<BacklinkIndex>>>>,
    barrier: Option<ProjectionBarrier>,
    root: PathBuf,
    slug: String,
) -> Result<Vec<BacklinkFacet>, String> {
    offload::run("backlink_facets", move || {
        let (metas, meta) = {
            let guard = workspace.lock();
            let ws = guard.as_ref().ok_or_else(|| ERR_LOADING.to_string())?;
            let id = find_by_slug(ws, &slug).ok_or_else(|| format!("page not found: {slug}"))?;
            let meta = page_meta_action(ws, id).ok_or_else(|| format!("page not found: {slug}"))?;
            (list_pages(ws), meta)
        };
        let (split, subtrees, mentions) = with_backlink_index(
            &workspace,
            index.as_deref(),
            barrier.as_ref(),
            &root,
            &metas,
            IndexNeed::Linked,
            |idx, ws| look_up_hits(idx, ws, &meta, true),
        )?;
        let by_hit: HashMap<&str, &[OutlineNode]> = split
            .direct
            .iter()
            .zip(&subtrees)
            .filter_map(|(b, kids)| Some((b.block_id.as_str(), &**kids.as_ref()?)))
            .collect();
        let scope = FilterScope::new(&metas, mentions);
        Ok(backlink_facets(&scope, &meta, &split.direct, |id| {
            by_hit.get(id).copied()
        }))
    })
    .await
}

/// How many namespace-only backlinks ride the wire per page.
///
/// The set is unbounded — a namespace with thousands of mentions is
/// normal on a real graph — and a client renders it as a collapsed
/// section, so the whole list was never going to be read. 50 is enough
/// to be useful when opened and small enough that the count, not the
/// payload, carries the scale.
pub(crate) const NAMESPACE_BACKLINK_CAP: usize = 50;

/// How many subtree nodes one `page_backlinks` reply may carry, summed
/// over every direct hit.
///
/// Direct hits have no breadth cap of their own, and a citing block's
/// children are four levels deep. The busiest page on the maintainer's
/// graph (853 direct hits, 3,572 subtree nodes behind 615 of them) went
/// from 753 KB to 2,486 KB per reply, about 0.5 KB per node, and the
/// panel refetches on every peer reload and every cross-page commit.
/// 2,000 nodes keeps that page near 1.7 MB (derived from the measured
/// per-node cost, not re-measured) and leaves an ordinary page, whose
/// citing blocks have a handful of children each, entirely unaffected.
/// Numbers in `docs/performance.md`.
pub const SUBTREE_NODE_BUDGET: usize = 2_000;

/// A lookup's answer: the split, plus each **direct** hit's stored
/// subtree, in the same order. Everything in it is a leaf clone or a
/// refcount, so it is safe to build while both locks are held.
struct Looked {
    split: outl_actions::SplitBacklinks,
    /// Parallel to `split.direct`. The deep copy into the reply is
    /// [`shape_reply`]'s, after the locks drop.
    subtrees: Vec<Option<Arc<[OutlineNode]>>>,
    /// The stored page keys of every direct hit, when the filter has a
    /// page clause; `None` otherwise (nothing gathered them).
    mentions: Option<HitMentions>,
    /// Ids of the shipped nodes the op log has folded. See [`collapsed_ids`].
    collapsed: HashSet<String>,
}

type HitLookup = (
    outl_actions::SplitBacklinks,
    Vec<Option<Arc<[OutlineNode]>>>,
    Option<HitMentions>,
);

/// The direct hits, each one's stored subtree, and (when asked) the page
/// keys behind them. `for_page_split` returns shallow leaves, and
/// `BacklinkIndex::subtree` is one hash lookup + `Arc` clone per direct
/// hit — together `O(refs)` with no subtree copied under the lock.
/// The owner of the one `.subtree(` call, shared by the reply and the
/// facets command.
fn look_up_hits(
    idx: &BacklinkIndex,
    ws: &Workspace,
    meta: &PageMeta,
    want_mentions: bool,
) -> HitLookup {
    let split = idx.for_page_split(ws, meta);
    let subtrees: Vec<_> = split
        .direct
        .iter()
        .map(|b| idx.subtree(&b.block_id))
        .collect();
    let mentions = want_mentions.then(|| idx.hit_mentions(&split.direct));
    (split, subtrees, mentions)
}

/// The phase-3 lookup of the reply: [`look_up_hits`] plus the folded marks.
fn look_up(idx: &BacklinkIndex, ws: &Workspace, meta: &PageMeta, want_mentions: bool) -> Looked {
    let (split, subtrees, mentions) = look_up_hits(idx, ws, meta, want_mentions);
    let collapsed = collapsed_ids(ws, &split.direct, &subtrees);
    Looked {
        split,
        subtrees,
        mentions,
        collapsed,
    }
}

/// Which of the direct hits and their stored subtrees are folded.
///
/// **The index cannot answer this, and must not try.** It is built from
/// the `.md`, and `Op::SetCollapsed` lives only in the op log: the fold
/// was moved out of the sidecar because a per-file write lost flips under
/// iCloud's last-write-wins (root `CLAUDE.md` invariant 7). So every
/// `collapsed` the index holds is `false`, and a fold made from a
/// backlink row never came back on the refetch. The page's own outline
/// has the same split and the same answer
/// (`read_page_outline_with_workspace` overlays the tree).
///
/// Read under the lookup's lock because the tree is the only place the
/// flag is. The cost is one `HashSet` probe per shipped node, bounded by
/// what the lookup already returns, and no node is copied here.
fn collapsed_ids(
    ws: &Workspace,
    direct: &[outl_actions::Backlink],
    subtrees: &[Option<Arc<[OutlineNode]>>],
) -> HashSet<String> {
    fn visit(ws: &Workspace, nodes: &[OutlineNode], out: &mut HashSet<String>) {
        for node in nodes {
            note_if_folded(ws, &node.id, out);
            visit(ws, &node.children, out);
        }
    }
    let mut out = HashSet::new();
    for b in direct {
        note_if_folded(ws, &b.block_id, &mut out);
    }
    for kids in subtrees.iter().flatten() {
        visit(ws, kids, &mut out);
    }
    out
}

/// A transient id (a block the sidecar does not cover) parses, but the
/// tree has never seen it, so it reads as expanded, the outline's rule.
fn note_if_folded(ws: &Workspace, id: &str, out: &mut HashSet<String>) {
    if parse_node_id(id).is_ok_and(|n| ws.tree().is_collapsed(n)) {
        out.insert(id.to_string());
    }
}

/// Write the folded flags back onto a node and its shipped subtree.
fn mark_collapsed(node: &mut OutlineNode, collapsed: &HashSet<String>) {
    node.collapsed = collapsed.contains(&node.id);
    for child in &mut node.children {
        mark_collapsed(child, collapsed);
    }
}

/// Shape a [`Looked`] into the reply, **holding no lock**.
///
/// A direct hit ships with its children (the capped subtree, copied here,
/// once per hit, **after** the sort, so [`SUBTREE_NODE_BUDGET`] is spent
/// on the rows the user sees first; hits past it ship shallow). The namespace
/// set ships through `into_shallow`: its rows are capped, collapsed and
/// text-only, and it can be drawn from thousands of hits.
///
/// Takes the lookup rather than the index + `&Workspace` on purpose: the
/// lookup is the only part that needs the workspace, and every sync
/// `#[tauri::command]` runs on the IPC thread, so time spent holding that
/// lock is time the window spends not accepting keystrokes. Sorting, the
/// `O(hits)` subtree copy and the `O(pages)` namespace walk all run after
/// the caller's locks drop.
///
/// The filter narrows the direct hits **before** the sort and the budget:
/// a filtered-out row never spends [`SUBTREE_NODE_BUDGET`]. One
/// [`FilterScope`] serves the filter and the relabel, so the reply builds
/// at most one name table.
fn shape_reply(
    looked: Looked,
    meta: &PageMeta,
    metas: &[PageMeta],
    backlinks_order: outl_config::BacklinksOrder,
    filter: BacklinkFilter,
) -> BacklinksReply {
    let Looked {
        split,
        subtrees,
        mentions,
        collapsed,
    } = looked;
    // Keyed by block id because the sort below moves the hits: the budget
    // is spent in the order the user sees, not the order the index walked.
    let mut subtrees: HashMap<String, Arc<[OutlineNode]>> = split
        .direct
        .iter()
        .zip(subtrees)
        .filter_map(|(b, kids)| Some((b.block_id.clone(), kids?)))
        .collect();
    let mut backlinks = split.direct;
    let backlinks_total = backlinks.len();
    let started = std::time::Instant::now();
    let scope = FilterScope::new(metas, mentions);
    apply_backlink_filter(&filter, &scope, meta, &mut backlinks, |id| {
        subtrees.get(id).map(|kids| &**kids)
    });
    // The stored value rides the reply as it is; the relabel and the
    // current-page drop are display-only and never written back (D4).
    let saved_backlinks_filter = filter.clone();
    let mut filter = filter;
    filter.relabel(&scope);
    filter.drop_current_page(meta);
    // A merge can make two stored clauses name one page: show one chip.
    let filter = filter.normalized();
    if !filter.is_empty() {
        debug!(
            hits = backlinks_total,
            kept = backlinks.len(),
            filter_us = started.elapsed().as_micros() as u64,
            "backlinks filter"
        );
    }
    sort_backlinks(&mut backlinks, backlinks_order.newest_first());
    let mut budget = SubtreeBudget::new(SUBTREE_NODE_BUDGET);
    let backlinks: Vec<_> = backlinks
        .into_iter()
        .map(|b| match subtrees.remove(&b.block_id) {
            Some(kids) if budget.admit(node_count(&kids)) => b.with_children(&kids),
            _ => b,
        })
        .map(|mut b| {
            if !collapsed.is_empty() {
                mark_collapsed(&mut b.source_block, &collapsed);
            }
            b
        })
        .collect();

    // Sort before truncating, or the 50 that ship are whichever the
    // walk happened to reach first rather than the newest.
    let namespace_backlinks_total = split.namespaced.len();
    let mut namespace_backlinks: Vec<_> = split
        .namespaced
        .into_iter()
        .map(|b| b.into_shallow())
        .collect();
    sort_backlinks(&mut namespace_backlinks, backlinks_order.newest_first());
    namespace_backlinks.truncate(NAMESPACE_BACKLINK_CAP);

    BacklinksReply {
        backlinks,
        backlinks_order,
        backlinks_filter: filter,
        saved_backlinks_filter,
        backlinks_total,
        namespace_backlinks,
        namespace_backlinks_total,
        // Derived from the page list phase 1 already read — the title
        // is where the `/` survives (the slug folds it), so the
        // namespace question is asked of titles. See
        // `outl_actions::namespace`.
        namespace_children: namespace_descendants(metas, &meta.title),
    }
}
