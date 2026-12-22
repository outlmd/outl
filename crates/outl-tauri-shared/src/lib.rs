//! Shared Tauri backend for the outl GUI clients (desktop + mobile).
//!
//! Both `outl-desktop/src-tauri` and `outl-mobile/src-tauri` used to keep
//! near-identical copies of the same nine files (state DTOs, helpers,
//! command bodies, workspace-open primitives, iroh wiring, plugin
//! service). This crate is the single owner of that surface; each client
//! keeps only thin `#[tauri::command]` wrappers plus what is genuinely
//! client-specific (desktop: settings / fs watcher / undo history; mobile:
//! iOS background sync / workspace picker).
//!
//! ## The two abstractions that absorb the real divergence
//!
//! - [`AppHost`] — implemented by each client's `AppState`. It hides the
//!   one structural difference between the clients: the desktop's storage
//!   root is `Arc<Mutex<Option<PathBuf>>>` (the workspace can be swapped at
//!   runtime), the mobile's is a plain `PathBuf` (a folder swap is a
//!   relaunch). Command bodies are generic over `S: AppHost`.
//! - [`StorageRootProvider`] — the same difference, but as an owned value
//!   the plugin thread can move into itself (see [`plugin_service`]).
//!
//! ## What this crate does NOT own
//!
//! - The `AppState` structs themselves (fields differ per client).
//! - `#[tauri::command]` functions — Tauri's `generate_handler!` needs
//!   concrete fns in the app crate, so each client registers 1–3 line
//!   wrappers that delegate here.
//! - The boot openers (`spawn_workspace_opener`) and the iroh *wiring*
//!   (which slot / return value the transport lands in) — those
//!   orchestrations are thin and genuinely divergent; only their
//!   primitives live here.
//! - Business logic. Everything that mutates the workspace shape still
//!   delegates to `outl-actions` — this crate is glue, same hard rule as
//!   the client crates.

pub mod boot_ready;
pub mod capture_inbox;
pub mod commands;
pub mod commit;
pub mod disk_index;
pub mod first_paint;
pub mod helpers;
pub mod history_external;
pub mod host;
pub mod iroh_sync;
pub mod merges;
pub mod offload;
pub mod ops_watermark;
pub mod page_preview;
pub mod plugin_dto;
pub mod plugin_service;
mod plugin_thread;
pub mod plugin_updates;
pub mod projection;
pub mod read_later;
pub mod reconcile;
pub mod reminder_runtime;
pub mod state;
pub mod surface;
pub mod workspace_open;
pub mod workspace_reload;
pub mod wrappers;

pub use boot_ready::{WorkspaceOpenFailure, WorkspaceReady};
pub use first_paint::{Expedite, FirstPaintGate};
pub use host::{AppHost, StorageRootProvider};
pub use page_preview::PAGE_PREVIEW_EVENT;
pub use plugin_service::{
    app_run_notifier, PluginClock, PluginLimits, PluginNotice, PluginRunNotifier, PluginService,
    WaitPolicy, PLUGIN_NOTICE_EVENT, PLUGIN_RAN_EVENT,
};
pub use plugin_updates::{PluginUpdateWatcher, PLUGIN_UPDATES_EVENT};
pub use projection::ProjectionWriter;
pub use state::{
    CreateBlockReply, CutBlockReply, PageView, ProjectionWriteFailed, TemplateDto,
    WorkspaceSummary, ERR_LOADING, PROJECTION_WRITE_FAILED_EVENT,
};
