//! The one workspace index every read-only GUI command shares.
//!
//! `resolve_embeds`, `resolve_page_embeds`, `search_blocks`,
//! `list_open_tasks`, `journal_days_with_content` and the block-pointer
//! copies each used to run `WorkspaceIndex::build`: every `.md` and
//! sidecar read and parsed, 0.7–0.85 s on a 3,474-page graph, and up to
//! four of them per page open (issue #690). They asked the same question
//! in the same breath, so they now share one answer (root `CLAUDE.md`,
//! invariant 15): an [`outl_md::index_cache::DiskIndexCache`] held by the
//! host and revalidated per call, ~25 ms on the same graph.
//!
//! ## Where the problem lives now (invariant 9)
//!
//! - **Who writes it:** only [`with_disk_index`], under the slot lock.
//!   No commit, reload or switch touches it: the cache asks the disk on
//!   every call, so a writer that forgets it exists cannot make it stale.
//! - **Who reads it:** the commands above, on the blocking pool, with no
//!   workspace lock held, plus the page-open sweep
//!   (`commands::exec::run_auto_run_blocks`), which takes the workspace
//!   lock *inside* its read. So the order is slot, then workspace, and
//!   nothing may take this slot while holding the workspace.
//! - **How a test gets its own copy:** the slot is per host
//!   ([`crate::host::AppHost::disk_index`]); a host returning `None`
//!   builds per call, as before.
//! - **What cleans it up:** a workspace switch is a different root, which
//!   rebuilds over the old index; the host drops it at exit.
//!
//! The retained index costs memory (a 230 MB peak to build on that
//! graph), which is why the slot is opt-in per host.

use std::path::Path;

use outl_md::index::WorkspaceIndex;
use outl_md::index_cache::DiskIndexCache;
use parking_lot::Mutex;

use crate::host::AppHost;
use crate::offload;
use crate::projection::ProjectionBarrier;

/// The slot a host keeps: empty until the first read builds it.
pub type DiskIndexSlot = Mutex<Option<DiskIndexCache>>;

/// Run `read` against a [`WorkspaceIndex`] that reflects the disk as it
/// is now, built once per host and revalidated on every call.
///
/// Waits for queued projections first, so a block committed a moment
/// ago is on disk before the index looks: the same rule
/// `page_backlinks` follows, and the one `copy_block_ref` needs to find
/// the block the user just typed. Must run off the IPC thread and
/// without the workspace lock held, since the projection worker takes
/// that lock to drain.
pub fn with_disk_index<R>(
    slot: Option<&DiskIndexSlot>,
    barrier: Option<&ProjectionBarrier>,
    root: &Path,
    read: impl FnOnce(&WorkspaceIndex) -> R,
) -> R {
    if let Some(barrier) = barrier {
        barrier.wait();
    }
    let Some(slot) = slot else {
        return read(&WorkspaceIndex::build(root));
    };
    let mut guard = slot.lock();
    let cache = match guard.take() {
        Some(mut cache) if cache.root() == root => {
            cache.refresh();
            cache
        }
        _ => DiskIndexCache::build(root),
    };
    read(guard.insert(cache).index())
}

/// [`with_disk_index`] for a command body: resolves the root, the slot
/// and the projection barrier off `state`, then runs `read` on the
/// blocking pool ([`crate::offload`]). Every read-only command that
/// needs the whole workspace's index goes through here, so none of them
/// can forget the barrier or build a private index beside the shared one.
pub async fn offload_with_disk_index<S, R>(
    state: &S,
    label: &'static str,
    read: impl FnOnce(&WorkspaceIndex) -> Result<R, String> + Send + 'static,
) -> Result<R, String>
where
    S: AppHost,
    R: Send + 'static,
{
    let root = state.storage_root()?;
    let slot = state.disk_index();
    let barrier = state.projection_writer().map(|w| w.barrier());
    offload::run(label, move || {
        with_disk_index(slot.as_deref(), barrier.as_ref(), &root, read)
    })
    .await
}
