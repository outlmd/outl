//! Desktop `AppState` + its [`AppHost`] projection.
//!
//! The wire types (`PageView`, `CreateBlockReply`, `WorkspaceSummary`,
//! `ERR_LOADING`) live in `outl-tauri-shared` and are re-exported here so
//! the rest of the crate keeps importing them from `crate::state`.
//!
//! `AppState` is created once at `setup` time and managed by Tauri so
//! every command has access via `State<'_, AppState>`. The mutable
//! fields are wrapped in `parking_lot::Mutex` because the user can
//! swap workspaces at runtime and the background opener thread writes
//! into them.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use outl_actions::{BacklinkIndex, HistoryStacks, SyncTransport};
use outl_core::hlc::HlcGenerator;
use outl_core::id::NodeId;
use outl_core::workspace::Workspace;
use outl_exec::RuntimeRegistry;
use outl_tauri_shared::workspace_open::WorkspaceGuards;
use outl_tauri_shared::{AppHost, ProjectionWriter};
use parking_lot::Mutex;

use crate::fs_watcher::WatcherHandle;
use crate::settings::Settings;

pub(crate) use outl_tauri_shared::{PageView, WorkspaceSummary, ERR_LOADING};

/// Shared mutable state held by Tauri.
pub(crate) struct AppState {
    /// The active workspace. `None` until [`crate::commands::workspace::set_workspace`]
    /// or the background opener completes.
    pub workspace: Arc<Mutex<Option<Workspace>>>,
    /// Filesystem root of the active workspace (parent of `ops/`,
    /// `journals/`, `pages/`). Tracks `workspace` 1:1.
    pub storage_root: Arc<Mutex<Option<PathBuf>>>,
    /// Cross-process locks held for the active workspace: the shared
    /// `<root>/.outl/.lock` every `outl` process takes, and the exclusive
    /// `<root>/ops/.lock-<actor>` write lock. Tracks `workspace` 1:1.
    ///
    /// `outl_tauri_shared::workspace_open::open_workspace_at` is the only
    /// writer — it installs the new set after a successful open, which
    /// releases the previous workspace's. Never acquire or drop a lock
    /// from this crate; `outl-core` owns the protocol.
    pub workspace_guards: Arc<Mutex<Option<WorkspaceGuards>>>,
    /// Which workspace the one automatic-backup thread snapshots.
    /// `open_workspace_at` is the only writer, after a successful open,
    /// so a switch retargets the existing thread instead of spawning
    /// another.
    pub backup_root: outl_actions::backup::BackupRoot,
    /// Per-device HLC generator. Static for the process lifetime —
    /// actors identify devices, not workspaces.
    pub hlc: HlcGenerator,
    /// User preferences and last opened workspace path.
    pub settings: Arc<Mutex<Settings>>,
    /// Where `settings.json` and `actor` live
    /// (`app.path().app_config_dir()`).
    pub app_config_dir: PathBuf,
    /// Code-block runtimes built once at startup. Shared between
    /// every `run_code_block` invocation. `Arc` so the command can
    /// clone-and-move into `spawn_blocking` without locking.
    pub registry: Arc<RuntimeRegistry>,
    /// Live filesystem watcher for the active workspace. Dropped
    /// (replaced) when the user switches workspaces; `None` while
    /// the picker is still up.
    pub fs_watcher: Arc<Mutex<Option<WatcherHandle>>>,
    /// Active P2P sync transport (`outl_sync_iroh::IrohSyncTransport`),
    /// when the config opts into `[sync] transport = "iroh"`. `None`
    /// for the default filesystem transport (the `notify` watcher
    /// covers change detection in that case).
    ///
    /// Held behind a `Mutex` because it's wired in on a background
    /// thread (the boot opener) after `AppState` is constructed, and
    /// the pairing / shutdown commands read it back. Stored as the
    /// `dyn SyncTransport` trait object so `announce_local_ops` /
    /// `shutdown` are reachable without re-importing the concrete type.
    pub iroh_transport: Arc<Mutex<Option<Arc<dyn SyncTransport>>>>,
    /// The same iroh transport as `iroh_transport`, but kept as the **concrete**
    /// type so the pairing commands can call `pair_host` / `pair_join` (which
    /// reuse the live sync endpoint — there is no separate pairing endpoint).
    /// `None` for the filesystem transport. Tracks `iroh_transport` 1:1; held
    /// concretely because pairing isn't a `SyncTransport` trait concern (the
    /// trait can't return `outl_sync_iroh::PeerEntry` without a dep cycle).
    pub iroh_pairing: Arc<Mutex<Option<outl_sync_iroh::IrohSyncTransport>>>,
    /// Per-page undo / redo stacks of rendered `.md` snapshots
    /// (`outl_actions::history::HistoryStacks`). `finish_in_page_with`
    /// records the pre-mutation render; `undo_page` / `redo_page`
    /// restore one through `outl_actions::restore_page_md` (the
    /// restore is ops in the log, never a rewrite). Fully cleared on
    /// workspace **switch**; on a peer-driven **reload** only the
    /// pages whose projection changed lose their stacks (see
    /// `commands::workspace::reload_workspace`).
    pub history: Arc<Mutex<HashMap<NodeId, HistoryStacks<String>>>>,
    /// Pre-computed backlinks index over the whole workspace. `None`
    /// while stale — `finish_in_page` clears it after a mutation and the
    /// peer reload clears it too, so the next `page_backlinks` rebuilds
    /// it (off the IPC thread) and every later navigation is an
    /// `O(refs)` lookup instead of a full `O(blocks)` re-scan.
    pub backlink_index: Arc<Mutex<Option<BacklinkIndex>>>,
    /// The disk index the read-only commands share (`resolve_embeds`,
    /// `search_blocks`, the block-pointer copies, …). Built on the first
    /// read and revalidated by file fingerprint on every later one, so
    /// no writer has to clear it (issue #690). See
    /// [`outl_tauri_shared::disk_index`].
    pub disk_index: Arc<outl_tauri_shared::disk_index::DiskIndexSlot>,
    /// Background `.md` + sidecar projection writer. Every mutation
    /// queues its page here instead of rendering + hashing + writing
    /// inline, so the commit never blocks the next keystroke on disk I/O
    /// (the outl async-writes default). See
    /// [`outl_tauri_shared::projection`].
    pub projection_writer: ProjectionWriter,
    /// Holds back everything a launch does not need on screen — the iroh
    /// endpoint, the filesystem watcher, the plugin host, the backup
    /// pass, the orphan sweep, the snapshot refresh — until the frontend
    /// reports a painted frame (or the gate's deadline elapses).
    ///
    /// `setup` arms that deadline. A gate with none is an app that syncs
    /// with nobody the moment a webview fails to report, which is why
    /// `FirstPaintGate`'s own docs make arming it the host's obligation.
    pub first_paint: Arc<outl_tauri_shared::FirstPaintGate>,
    /// Latched "the workspace is published", so `wait_workspace_ready`
    /// is a wait rather than the 500 ms poll `App.tsx` used to run.
    /// The boot opener and `set_workspace` are its only publishers, and
    /// both call `publish()` **after** filling the slot — a waiter that
    /// wakes to `ERR_LOADING` is the poll this replaced.
    pub workspace_ready: Arc<outl_tauri_shared::WorkspaceReady>,

    /// `[calendar] week_start` and `journal_title_format` from the global
    /// config, read once at boot beside the timezone. `None` keeps what
    /// this surface has always drawn (Monday, the plain journal title).
    /// The timezone is restart-to-apply; `update_settings` refreshes the
    /// title format here so `workspace_stats` never brings the boot value
    /// back after a save.
    pub calendar: Mutex<outl_tauri_shared::state::CalendarPrefs>,

    /// The one `outl://daily/…?append=…` proposal waiting for the user's
    /// yes. Written by the deep-link path (`deep_link::payload_for`),
    /// read and cleared by the three `deep_link_append_*` commands; the
    /// webview only ever holds its nonce.
    pub pending_link_append: outl_actions::link_append::PendingLinkAppend,

    /// What the capture drain does with a read-later link: the plugin
    /// handler, the verdicts waiting for the next drain, and the wake that
    /// asks the webview to drain again. `None` makes every link a plain
    /// line. See [`outl_tauri_shared::read_later`].
    pub read_later: Option<outl_tauri_shared::read_later::ReadLaterJobs>,
}

/// The desktop's projection onto the shared command surface. The one
/// structural divergence from mobile — the swap-capable
/// `Arc<Mutex<Option<PathBuf>>>` storage root — is absorbed by
/// `storage_root()` returning the [`ERR_LOADING`] sentinel while no
/// workspace is open.
impl AppHost for AppState {
    fn workspace(&self) -> &Mutex<Option<Workspace>> {
        &self.workspace
    }

    fn workspace_arc(&self) -> std::sync::Arc<Mutex<Option<Workspace>>> {
        self.workspace.clone()
    }

    fn hlc(&self) -> &HlcGenerator {
        &self.hlc
    }

    fn storage_root(&self) -> Result<PathBuf, String> {
        self.storage_root
            .lock()
            .clone()
            .ok_or_else(|| ERR_LOADING.to_string())
    }

    fn sync_transport(&self) -> Option<Arc<dyn SyncTransport>> {
        self.iroh_transport.lock().clone()
    }

    fn exec_registry(&self) -> Arc<RuntimeRegistry> {
        self.registry.clone()
    }

    fn history(&self) -> Option<&Mutex<HashMap<NodeId, HistoryStacks<String>>>> {
        Some(&self.history)
    }

    fn history_arc(&self) -> Option<Arc<outl_tauri_shared::host::HistoryMap>> {
        Some(self.history.clone())
    }

    fn backlink_index(&self) -> Option<Arc<Mutex<Option<BacklinkIndex>>>> {
        Some(self.backlink_index.clone())
    }

    fn disk_index(&self) -> Option<Arc<outl_tauri_shared::disk_index::DiskIndexSlot>> {
        Some(self.disk_index.clone())
    }

    fn projection_writer(&self) -> Option<&ProjectionWriter> {
        Some(&self.projection_writer)
    }

    fn first_paint_gate(&self) -> Option<&Arc<outl_tauri_shared::FirstPaintGate>> {
        Some(&self.first_paint)
    }

    fn workspace_ready(&self) -> Option<&Arc<outl_tauri_shared::WorkspaceReady>> {
        Some(&self.workspace_ready)
    }

    fn pending_link_append(&self) -> Option<&outl_actions::link_append::PendingLinkAppend> {
        Some(&self.pending_link_append)
    }

    fn read_later(&self) -> Option<&outl_tauri_shared::read_later::ReadLaterJobs> {
        self.read_later.as_ref()
    }
}
