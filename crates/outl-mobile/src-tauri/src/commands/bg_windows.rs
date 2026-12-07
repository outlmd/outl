//! The background windows the system granted this device, for
//! Settings → Background sync.
//!
//! Mobile only and hand-written, like `outl_sync_now`: nothing in the shared
//! command catalog reads it, because the log is a mobile concept (the desktop
//! has no background windows) and its body is a path plus a file read with no
//! workspace behind it.
//!
//! The file is per device and sits beside `identity.key` in the app local data
//! dir, never in the workspace, so no sync transport carries it
//! ([`crate::bg_sync::window_log`] owns the format and why).

use crate::bg_sync::window_log::{self, BgSyncWindow};

/// The last windows, newest first (at most twenty). An absent, oversized or
/// unreadable file is an empty list: this is a diagnostic, and a corrupt one
/// must not be the reason the settings screen fails to open.
///
/// Async, though the read is one small bounded file: it runs on the async
/// runtime rather than the IPC thread, like every command that touches disk.
#[tauri::command]
pub async fn bg_sync_windows(app: tauri::AppHandle) -> Result<Vec<BgSyncWindow>, String> {
    let dir = crate::iroh_sync::iroh_dir(&app)?;
    Ok(window_log::read(&dir))
}
