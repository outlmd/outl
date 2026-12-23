//! The host's one cached backlinks index: how a read gets one that
//! reflects the op log, building it from disk when the slot cannot serve.
//!
//! Three readers share it: the backlinks panel, the graph view and the
//! unlinked references list. Only the last one needs the unlinked half,
//! so the slot holds a plain index until somebody asks for that list.

use std::path::Path;

use outl_actions::{
    build_backlink_index_from_disk, build_backlink_index_from_disk_with_unlinked, BacklinkIndex,
    PageMeta,
};
use outl_core::workspace::Workspace;
use parking_lot::Mutex;

use crate::projection::ProjectionBarrier;
use crate::state::ERR_LOADING;

use super::view_prefs;

/// Which halves of the index a reader looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IndexNeed {
    /// Linked references only: any cached index serves.
    Linked,
    /// Unlinked references too.
    Unlinked,
}

/// Run `look` against a backlinks index that reflects the op log: the
/// host's cached slot when it is warm, a from-disk build when it is not.
///
/// The one owner of phases 2 and 3 of `page_backlinks`, shared with
/// `commands::graph` and `commands::unlinked_references` so the graph
/// view and both halves of the backlinks panel fill **one** slot. A second
/// copy would pay the `O(blocks)` build twice and, worse, could take the
/// two locks in a different order. Called on a blocking pool thread, never
/// the IPC thread.
///
/// `look` runs with **both** locks held (workspace, then index), so it
/// does the lookup and nothing else: anything that can run without the
/// workspace belongs to the caller, after this returns. `index` is
/// `None` for a host without a cached slot, which gets a one-shot build
/// and leaves nothing behind. `metas` is the page list the caller read
/// under its own brief lock; the build reads those pages' `.md`.
///
/// `need` says whether `look` reads the unlinked half. A cached index
/// without it counts as stale for [`IndexNeed::Unlinked`] and is rebuilt
/// with it; an index that has it serves both.
///
/// Phase 2: build the index FROM DISK when stale — reads the `.md`
/// projection, touches no `Workspace`, holds NO lock. This is what
/// keeps opening the journal / pressing Esc from freezing: the
/// O(blocks) work never materializes the vault and never blocks an
/// edit waiting on the workspace lock.
///
/// Phase 3: O(refs) lookup under a brief lock (`for_page` reads the
/// page's own `template::` property; no block-text scan). Only the
/// lookup is under it — and that includes fetching each direct
/// hit's subtree, which is a refcount bump (`look_up`), never the
/// deep copy: a synchronous `#[tauri::command]` runs on the
/// IPC thread, so whatever this holds the workspace for is time the
/// window is not taking keystrokes (`UX.md` → Never block a
/// keystroke). Sorting, the shallow projection and the namespace
/// walk need no `Workspace`, so `shape_reply` runs after both locks
/// drop.
///
/// **Workspace first, then the index — never the other way round.**
/// A commit holds the workspace lock for the whole of
/// `finish_in_page_with` and drops the cached index from inside it
/// (`invalidate_backlink_index`), so this thread taking the index
/// lock first and then waiting on the workspace is an ABBA deadlock
/// with no timeout: the app freezes until it is force-quit. A paste
/// is the reliable way in, because it commits twice (draft flush +
/// the paste) and each commit refreshes this panel.
/// See `tests/backlinks_commit_deadlock.rs`.
///
/// Nothing ties the build to the lookup: a commit can run
/// `invalidate_backlink_index` in between and legitimately empty
/// the slot again. That is a retry, never a panic: a panic in this
/// blocking task surfaces as a join error the frontend ignores, and
/// the panel silently stops refreshing.
///
/// **A build is cached only when it read what the op log held.** The
/// build reads the `.md` projection, and two things can put the log
/// ahead of that disk, each of which once installed an index that
/// every later ask was served from. `o` on a backlink row then made
/// a block no refetch could show, with no notice either, because the
/// client only speaks when it knows the block is off screen:
///
/// - **A projection still queued.** Both GUI hosts write the `.md`
///   on a background thread, and the client refetches the moment
///   the commit replies. So the build first waits for every
///   projection queued before it (`wait_for_queued_projections`),
///   which costs this background thread a wait and the IPC thread
///   nothing.
/// - **An op landing mid-build.** The generation is read *before*
///   that wait: an op it counts was queued before the barrier, so
///   its page is on disk; an op after it moves the generation, and
///   the build is served to this caller (it asked before that op)
///   but not cached, so the next ask builds again. Asked of the op
///   log, because a `PatchPage` commit can land mid-build too. Ops
///   that are all view-state writes (a fold) change no `.md`: cached.
pub(crate) fn with_backlink_index<R>(
    workspace: &Mutex<Option<Workspace>>,
    index: Option<&Mutex<Option<BacklinkIndex>>>,
    barrier: Option<&ProjectionBarrier>,
    root: &Path,
    metas: &[PageMeta],
    need: IndexNeed,
    look: impl Fn(&BacklinkIndex, &Workspace) -> R,
) -> Result<R, String> {
    let build = || match need {
        IndexNeed::Linked => build_backlink_index_from_disk(metas, root),
        IndexNeed::Unlinked => build_backlink_index_from_disk_with_unlinked(metas, root),
    };
    let serves = |idx: &BacklinkIndex| need == IndexNeed::Linked || idx.has_unlinked();
    // Served, never cached: the host has no slot, or commits are
    // invalidating faster than the cache refills (marginally stale is
    // fine, the next refresh re-caches).
    let one_shot = || -> Result<R, String> {
        wait_for_queued_projections(barrier);
        let idx = build();
        let guard = workspace.lock();
        let ws = guard.as_ref().ok_or_else(|| ERR_LOADING.to_string())?;
        Ok(look(&idx, ws))
    };
    let Some(index) = index else {
        return one_shot();
    };
    for _ in 0..3 {
        if !index.lock().as_ref().is_some_and(serves) {
            let started = {
                let guard = workspace.lock();
                generation_of(guard.as_ref().ok_or_else(|| ERR_LOADING.to_string())?)
            };
            wait_for_queued_projections(barrier);
            let fresh = build();
            let guard = workspace.lock();
            let ws = guard.as_ref().ok_or_else(|| ERR_LOADING.to_string())?;
            if !view_prefs::build_still_current(ws, started) {
                return Ok(look(&fresh, ws));
            }
            let mut g = index.lock();
            if !g.as_ref().is_some_and(serves) {
                let replaced = g.replace(fresh);
                // Freeing a whole index is not work to do under the locks.
                drop(g);
                drop(guard);
                drop(replaced);
            }
        }
        let guard = workspace.lock();
        let ws = guard.as_ref().ok_or_else(|| ERR_LOADING.to_string())?;
        let g = index.lock();
        match g.as_ref() {
            Some(idx) if serves(idx) => return Ok(look(idx, ws)),
            // Invalidated (or refilled by a plain build) between the build
            // and the lookup: drop both locks and rebuild.
            _ => continue,
        }
    }
    one_shot()
}

/// Block until the host's background `.md` writer has written everything
/// queued so far, so a from-disk build reads what the op log holds. A
/// host with no writer projects inline and has nothing to wait for.
fn wait_for_queued_projections(barrier: Option<&ProjectionBarrier>) {
    if let Some(barrier) = barrier {
        barrier.wait();
    }
}

/// Where the op log stands: its length and its newest op's clock. Any
/// mutation moves at least one of the two (a rolled-back op and its
/// replacement share a length, never an HLC).
pub(super) type LogGeneration = (usize, Option<outl_core::hlc::Hlc>);

pub(super) fn generation_of(ws: &Workspace) -> LogGeneration {
    (ws.log().len(), ws.log().last().map(|op| op.ts))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The install guard is only as good as this answer: a commit that
    /// left the generation where it was would let a pre-commit build be
    /// installed. Every gesture a backlink row makes is asked, the fold
    /// included, because a fold writes one op and no block.
    #[test]
    fn every_committed_op_moves_the_log_generation() {
        use outl_actions::{append_block, open_or_create_page, set_block_collapsed, PageKind};
        use outl_core::hlc::HlcGenerator;
        use outl_core::id::ActorId;

        let actor = ActorId::new();
        let hlc = HlcGenerator::new(actor);
        let mut ws = Workspace::open_in_memory(actor).expect("in-memory workspace");
        let page =
            open_or_create_page(&mut ws, &hlc, "notes", "Notes", PageKind::Page).expect("a page");

        let before = generation_of(&ws);
        assert_eq!(generation_of(&ws), before, "asking twice moves nothing");

        let block =
            append_block(&mut ws, &hlc, Some(page), Some("cites [[target]]")).expect("a block");
        let after_create = generation_of(&ws);
        assert_ne!(after_create, before, "a create moves it");

        set_block_collapsed(&mut ws, &hlc, block, true).expect("a fold");
        assert_ne!(generation_of(&ws), after_create, "and so does a fold");
    }
}
