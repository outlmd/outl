//! The in-memory copy of this device's backlink filters.
//!
//! `page_backlinks` runs on every peer reload and every cross-page commit,
//! and the filter it applies lives in `backlink-filters-<actor>.json`.
//! Reading that file each time is invariant 15's "a repeated question
//! answered once": the slot reads it the first time, and again only when
//! `(root, actor)` changes (a workspace swap on the desktop).
//!
//! Invariant 9, for the state this slot carries:
//!
//! - **who writes:** [`BacklinkFilterSlot::set`], reached only through
//!   `set_backlinks_filter`, into this device's own file;
//! - **who reads:** `page_backlinks`, through [`BacklinkFilterSlot::filter_for`];
//! - **a test's own copy:** the slot is a value, not a global; the path
//!   comes from the `root` and `actor` arguments;
//! - **what cleans it up:** `outl_actions::BacklinkFilterBook` prunes dead
//!   page ids on write, and losing the file is harmless.
//!
//! **Lock order.** The mutex is never taken while the workspace or the
//! index lock is held, and never across an `await`.

use std::path::{Path, PathBuf};

use outl_actions::{BacklinkFilter, BacklinkFilterBook};
use outl_core::id::ActorId;
use parking_lot::Mutex;
use tracing::warn;

type Loaded = (PathBuf, ActorId, BacklinkFilterBook);

/// See the module doc.
#[derive(Default)]
pub struct BacklinkFilterSlot {
    book: Mutex<Option<Loaded>>,
}

impl BacklinkFilterSlot {
    /// Run `f` on the book for `(root, actor)`, loading it the first time
    /// and again when either differs from what is held.
    fn with_book<R>(
        &self,
        root: &Path,
        actor: &ActorId,
        f: impl FnOnce(&mut BacklinkFilterBook) -> R,
    ) -> R {
        let mut guard = self.book.lock();
        let fresh = !matches!(&*guard, Some((r, a, _)) if r == root && a == actor);
        if fresh {
            *guard = Some((
                root.to_path_buf(),
                *actor,
                BacklinkFilterBook::load(root, actor),
            ));
        }
        let (_, _, book) = guard.as_mut().expect("the book was just installed");
        f(book)
    }

    /// The filter saved for `page_id`; empty when none.
    pub fn filter_for(&self, root: &Path, actor: &ActorId, page_id: &str) -> BacklinkFilter {
        self.with_book(root, actor, |book| book.get(page_id))
    }

    /// Save `filter` for `page_id` and return it normalized. A write error
    /// is `warn!`ed and never returned: the in-memory copy is already
    /// updated, and losing the file is harmless.
    pub fn set(
        &self,
        root: &Path,
        actor: &ActorId,
        page_id: &str,
        filter: BacklinkFilter,
        live_page_ids: &[&str],
    ) -> BacklinkFilter {
        let normalized = filter.normalized();
        self.with_book(root, actor, |book| {
            book.set(
                root,
                actor,
                page_id,
                normalized.clone(),
                live_page_ids.iter().copied(),
            )
            .unwrap_or_else(|e| {
                warn!("backlink filters: could not save for {page_id}: {e}");
                normalized
            })
        })
    }
}

/// This device's filter for `page_id`: from the host's slot, or (a host
/// without one) from the file, once per call.
pub(crate) fn load(
    slot: Option<&BacklinkFilterSlot>,
    root: &Path,
    actor: &ActorId,
    page_id: &str,
) -> BacklinkFilter {
    match slot {
        Some(slot) => slot.filter_for(root, actor, page_id),
        None => BacklinkFilterBook::load(root, actor).get(page_id),
    }
}

pub(crate) fn save(
    slot: Option<&BacklinkFilterSlot>,
    root: &Path,
    actor: &ActorId,
    page_id: &str,
    filter: BacklinkFilter,
    live: &[&str],
) -> BacklinkFilter {
    if let Some(slot) = slot {
        return slot.set(root, actor, page_id, filter, live);
    }
    let normalized = filter.normalized();
    let mut book = BacklinkFilterBook::load(root, actor);
    book.set(
        root,
        actor,
        page_id,
        normalized.clone(),
        live.iter().copied(),
    )
    .unwrap_or_else(|e| {
        warn!("backlink filters: could not save for {page_id}: {e}");
        normalized
    })
}
