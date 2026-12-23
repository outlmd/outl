//! The synced backlinks view on the Tauri side (RFC 0683): the section-fold
//! command, and the three phase-1 shapes `page_backlinks` runs before it
//! touches the index.
//!
//! **Nothing here decides a value.** Reading, defaulting and the
//! compare-and-set are `outl_actions::view_prefs`; the three-way merge of a
//! client's edit is `outl_actions::reconcile_for_write`. What lives here is
//! the lock discipline around them, because it is the part a type cannot
//! enforce (root `CLAUDE.md` invariant 15):
//!
//! - **a read is one brief shared lock** and writes nothing (D4);
//! - **a filter write reconciles with no lock held.** The reconcile builds a
//!   name table, `O(pages)`, so it runs between two brief locks: one that
//!   copies the page list and the stored value out, one that does the
//!   compare-and-set. `view_prefs::set_backlinks_filter` takes no metas and
//!   no scope, so a name table cannot be built under the workspace lock
//!   even by a later edit that forgets this paragraph;
//! - **a concurrent set re-reconciles instead of overwriting.** The CAS
//!   answers `Stale(now)` when the stored value moved (a second command, or
//!   a peer reload that swapped the workspace), and the loop reconciles
//!   again against `now`, at most `MAX_ROUNDS` times, the bounded-retry
//!   shape of `publish_replayed` in `workspace_reload.rs`.
//!
//! These keys change neither the `.md` nor the sidecar, so a write goes
//! straight through `Workspace::apply` like `set_block_collapsed`, never
//! `commit_page`: its default refresh would drop the whole backlinks index
//! on every click.

use outl_actions::view_prefs::{self, FilterWrite};
use outl_actions::{
    find_by_slug, list_pages, page_meta as page_meta_action, reconcile_for_write, BacklinkFilter,
    FilterScope, FoldSection, PageMeta, SectionFolds,
};
use outl_config::BacklinksOrder;
use outl_core::hlc::HlcGenerator;
use outl_core::workspace::Workspace;
use parking_lot::Mutex;

use crate::commit::announce_view_state;
use crate::helpers::{parse_node_id, with_ws_mut};
use crate::host::AppHost;
use crate::offload;

use super::backlink_index_slot::{generation_of, LogGeneration};

/// How many times a filter write re-reconciles after the stored value moved
/// under it before it says so.
const MAX_ROUNDS: usize = 3;

/// The sentence a set that lost every round returns. Nothing was written.
const FILTER_MOVED: &str = "The backlinks filter changed while saving. Try again.";

/// A write a backlinks request carries (RFC 0683). The write lands in phase
/// 1, and the reply is computed from what is stored afterwards.
pub(crate) enum ReplyWrite {
    /// An edit of the page's filter: `base` is what the client was looking at
    /// (display space), `next` what it made of it. Only the difference is
    /// merged into the stored value.
    Filter {
        base: BacklinkFilter,
        next: BacklinkFilter,
    },
    /// The workspace's backlinks direction.
    Order(BacklinksOrder),
}

/// What `page_backlinks` needs from the workspace before the index: the
/// page, the page list, and the two synced values, all read under one brief
/// lock.
pub(crate) struct Phase1 {
    pub meta: PageMeta,
    pub metas: Vec<PageMeta>,
    /// The page's stored filter, un-relabelled.
    pub filter: BacklinkFilter,
    /// `None` = unset: the caller applies the `config.toml` default.
    pub order: Option<BacklinksOrder>,
    /// An op was appended, so the caller announces it.
    pub wrote: bool,
}

fn read_in(ws: &Workspace, slug: &str) -> Result<Phase1, String> {
    let id = find_by_slug(ws, slug).ok_or_else(|| format!("page not found: {slug}"))?;
    let meta = page_meta_action(ws, id).ok_or_else(|| format!("page not found: {slug}"))?;
    Ok(Phase1 {
        filter: view_prefs::backlinks_filter(ws, id),
        order: view_prefs::backlinks_order(ws),
        metas: list_pages(ws),
        meta,
        wrote: false,
    })
}

/// Whether an index built from disk after `started` was read is still the
/// right one. A fold, an order flip or a filter write appends an op but
/// changes no `.md`, and the build reads only `.md` files, so those must
/// not keep a cold build from being cached (invariant 15, the branch that
/// does something).
pub(super) fn build_still_current(ws: &Workspace, started: LogGeneration) -> bool {
    generation_of(ws) == started || view_prefs::only_view_state_ops_since(ws, started.0, started.1)
}

/// Phase 1 of a plain read: nothing is written.
pub(crate) fn read(workspace: &Mutex<Option<Workspace>>, slug: &str) -> Result<Phase1, String> {
    offload::locked(workspace, |ws| read_in(ws, slug))
}

/// Phase 1 of a direction toggle: write the workspace order, then read, under
/// one brief lock. No name table on this branch.
pub(crate) fn write_order(
    workspace: &Mutex<Option<Workspace>>,
    hlc: &HlcGenerator,
    slug: &str,
    order: BacklinksOrder,
) -> Result<Phase1, String> {
    offload::locked_mut(workspace, |ws| {
        // The slug is judged before the write: a page a peer deleted must
        // not leave an op in the log behind an error and no announce.
        if find_by_slug(ws, slug).is_none() {
            return Err(format!("page not found: {slug}"));
        }
        let wrote = view_prefs::set_backlinks_order(ws, hlc, order).map_err(|e| e.to_string())?;
        Ok(Phase1 {
            wrote,
            ..read_in(ws, slug)?
        })
    })
}

/// Phase 1 of a filter edit: merge the client's `base -> next` edit into the
/// stored value and write it, see the module doc for the lock shape.
///
/// A `CurrentPage` refusal returns its sentence verbatim and writes nothing.
pub(crate) fn write_filter(
    workspace: &Mutex<Option<Workspace>>,
    hlc: &HlcGenerator,
    slug: &str,
    base: BacklinkFilter,
    next: BacklinkFilter,
) -> Result<Phase1, String> {
    write_filter_with(workspace, hlc, slug, base, next, |_| {})
}

/// [`write_filter`] with `between(round)` called after the reconcile and
/// before the compare-and-set, with no lock held: the window a peer reload
/// or a second command can move the stored value in, which a test needs to
/// land an edit in.
fn write_filter_with(
    workspace: &Mutex<Option<Workspace>>,
    hlc: &HlcGenerator,
    slug: &str,
    base: BacklinkFilter,
    next: BacklinkFilter,
    mut between: impl FnMut(usize),
) -> Result<Phase1, String> {
    // 1a: one brief shared lock copies everything the merge needs out.
    let mut seen = read(workspace, slug)?;
    let page = parse_node_id(&seen.meta.id)?;
    for round in 0..MAX_ROUNDS {
        // No lock held: this is the only place a name table is built.
        let reconciled = reconcile_for_write(
            &seen.filter,
            base.clone(),
            next.clone(),
            &FilterScope::new(&seen.metas, None),
            &seen.meta,
        )
        .map_err(|e| e.to_string())?;
        between(round);
        // 1b: the compare-and-set, and the order, under one brief lock.
        let outcome = offload::locked_mut(workspace, |ws| {
            let write = view_prefs::set_backlinks_filter(ws, hlc, page, &seen.filter, &reconciled)
                .map_err(|e| e.to_string())?;
            Ok((write, view_prefs::backlinks_order(ws)))
        })?;
        match outcome {
            (FilterWrite::Stale(now), _) => seen.filter = now,
            (write, order) => {
                seen.filter = reconciled;
                seen.order = order;
                seen.wrote = write == FilterWrite::Written;
                return Ok(seen);
            }
        }
    }
    Err(FILTER_MOVED.to_string())
}

/// Fold or unfold one section for every device and return the folds as
/// stored after the write.
///
/// Sync, like `set_block_collapsed`: one hash lookup and at most one op, so
/// there is nothing to move off the IPC thread. Announces when an op was
/// appended, so the other device follows within a beat.
pub fn set_section_folded<S: AppHost>(
    state: &S,
    section: FoldSection,
    folded: bool,
) -> Result<SectionFolds, String> {
    let (folds, wrote) = with_ws_mut(state, |ws| {
        let wrote = view_prefs::set_section_folded(ws, state.hlc(), section, folded)
            .map_err(|e| e.to_string())?;
        Ok((view_prefs::section_folds(ws), wrote))
    })?;
    if wrote {
        announce_view_state(state.sync_transport().as_deref(), state.hlc());
    }
    Ok(folds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use outl_actions::{open_or_create_page, BacklinkFilterClause, BacklinkFilterFacet, PageKind};
    use outl_core::id::ActorId;

    fn text(raw: &str) -> BacklinkFilter {
        BacklinkFilter {
            clauses: vec![BacklinkFilterClause {
                facet: BacklinkFilterFacet::text(raw).expect("a word"),
                exclude: false,
            }],
        }
    }

    fn page_workspace() -> (Mutex<Option<Workspace>>, HlcGenerator) {
        let hlc = HlcGenerator::new(ActorId::new());
        let mut ws = Workspace::open_in_memory(hlc.actor()).expect("workspace");
        open_or_create_page(&mut ws, &hlc, "p", "P", PageKind::Page).expect("page");
        (Mutex::new(Some(ws)), hlc)
    }

    fn stored(workspace: &Mutex<Option<Workspace>>) -> BacklinkFilter {
        let guard = workspace.lock();
        let ws = guard.as_ref().expect("workspace");
        let id = find_by_slug(ws, "p").expect("page");
        view_prefs::backlinks_filter(ws, id)
    }

    /// The stored value moves between the reconcile and the compare-and-set
    /// (a second command, or a peer reload swapping the workspace). The
    /// write must re-reconcile against what is there now, so both edits
    /// survive, instead of overwriting the one it did not see.
    #[test]
    fn a_concurrent_set_rereconciles() {
        let (workspace, hlc) = page_workspace();
        let peer = HlcGenerator::new(ActorId::new());
        let mut rounds = 0;
        let out = write_filter_with(
            &workspace,
            &hlc,
            "p",
            BacklinkFilter::default(),
            text("beta"),
            |round| {
                rounds = round + 1;
                if round == 0 {
                    let mut guard = workspace.lock();
                    let ws = guard.as_mut().expect("workspace");
                    let id = find_by_slug(ws, "p").expect("page");
                    view_prefs::set_backlinks_filter(
                        ws,
                        &peer,
                        id,
                        &BacklinkFilter::default(),
                        &text("alpha"),
                    )
                    .expect("the peer's write");
                    // Two unrelated generators share no clock, so make ours
                    // later in wall time or the HLC tie-break (actor id)
                    // decides which write wins and the test flakes.
                    std::thread::sleep(std::time::Duration::from_millis(3));
                }
            },
        )
        .expect("the second round lands");

        assert_eq!(rounds, 2, "one Stale, one write");
        assert!(out.wrote);
        let labels: Vec<_> = stored(&workspace)
            .clauses
            .iter()
            .map(|c| serde_json::to_value(&c.facet).expect("json")["query"].clone())
            .collect();
        assert_eq!(labels.len(), 2, "the peer's clause and ours: {labels:?}");
    }

    /// A value that keeps moving is reported, never written over.
    #[test]
    fn a_set_that_loses_every_round_says_so_and_writes_nothing() {
        let (workspace, hlc) = page_workspace();
        let peer = HlcGenerator::new(ActorId::new());
        let result = write_filter_with(
            &workspace,
            &hlc,
            "p",
            BacklinkFilter::default(),
            text("beta"),
            |round| {
                let mut guard = workspace.lock();
                let ws = guard.as_mut().expect("workspace");
                let id = find_by_slug(ws, "p").expect("page");
                let before = view_prefs::backlinks_filter(ws, id);
                view_prefs::set_backlinks_filter(
                    ws,
                    &peer,
                    id,
                    &before,
                    &text(&format!("peer{round}")),
                )
                .expect("the peer's write");
            },
        );
        assert_eq!(result.err().as_deref(), Some(FILTER_MOVED));
        assert!(
            !serde_json::to_string(&stored(&workspace))
                .expect("json")
                .contains("beta"),
            "our clause never landed"
        );
    }

    /// A page the client still shows but a peer deleted: the order flip is
    /// refused, and nothing is written behind the error.
    #[test]
    fn an_order_flip_for_a_missing_page_writes_nothing() {
        let (workspace, hlc) = page_workspace();
        let len = |w: &Mutex<Option<Workspace>>| w.lock().as_ref().expect("workspace").log().len();
        let before = len(&workspace);
        let err = write_order(&workspace, &hlc, "gone", BacklinksOrder::Oldest);
        assert!(err.is_err());
        assert_eq!(len(&workspace), before, "no op behind the error");
    }

    /// A section fold landing during a cold build must not keep the build
    /// from being cached; an op that can change a `.md` still must.
    #[test]
    fn a_fold_during_a_build_keeps_it_current_but_a_block_does_not() {
        let (workspace, hlc) = page_workspace();
        let mut guard = workspace.lock();
        let ws = guard.as_mut().expect("workspace");
        let started = generation_of(ws);
        assert!(build_still_current(ws, started), "nothing moved");

        let flip = !view_prefs::section_folds(ws).backlinks;
        view_prefs::set_section_folded(ws, &hlc, FoldSection::Backlinks, flip).expect("a fold");
        assert_ne!(generation_of(ws), started, "the fold moved the generation");
        assert!(build_still_current(ws, started), "but no .md changed");

        let page = find_by_slug(ws, "p").expect("page");
        outl_actions::append_block(ws, &hlc, Some(page), Some("x")).expect("a block");
        assert!(
            !build_still_current(ws, started),
            "a block can change a .md"
        );
    }
}
