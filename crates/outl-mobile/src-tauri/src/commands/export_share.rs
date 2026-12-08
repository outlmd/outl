//! Hand an export to the iOS share sheet.
//!
//! Mobile only and hand-written, like `bg_sync_windows`: the shared command
//! catalog has no body for it because the desktop has no share sheet, and
//! the interesting logic (validate the folder, pack the zip) already lives in
//! `outl_actions::export_zip`. What stays here is wiring.
//!
//! On iOS the export folder sits in the app sandbox, where the Files app
//! cannot reach it (`docs/ios-platform.md` → "Sharing an export"). The way out
//! is one `outl-export-<stamp>.zip` in the system share sheet: Save to Files,
//! iCloud Drive, AirDrop, another app.
//!
//! The command resolves once the sheet is *queued*. Whether the user saves or
//! cancels is not reported back, and a cancel is not an error.

use std::path::PathBuf;

use outl_tauri_shared::{offload, AppHost};
use tauri::State;

use crate::state::AppState;

/// Folder under the OS temp dir where the share zip is staged. Outside the
/// workspace, so no sync transport carries it, and the OS may reap it.
const STAGING_DIR: &str = "outl-share";

/// Zip the export folder `dir` and open the share sheet on the result.
///
/// `dir` comes from the webview, so it is only accepted when it is an
/// `outl-export-*` folder directly under the export parent (the same parent
/// `export_markdown` defaults to). The Markdown folder is never modified or
/// deleted; only the staged zip is, once the sheet closes or on the next
/// share.
#[tauri::command]
pub async fn share_export(state: State<'_, AppState>, dir: String) -> Result<(), String> {
    if !cfg!(target_os = "ios") {
        return Err("Sharing an export is only on iPhone and iPad for now".to_owned());
    }
    let root = state.storage_root()?;
    let parent = root
        .parent()
        .map(PathBuf::from)
        .ok_or_else(|| format!("{} has no parent folder", root.display()))?;
    let dir = PathBuf::from(dir);
    let zip = offload::run("share_export", move || {
        let dir = outl_actions::resolve_export_dir(&parent, &dir)
            .map_err(|e| format!("cannot share {}: {e}", dir.display()))?;
        let staging = std::env::temp_dir().join(STAGING_DIR);
        outl_actions::zip_export(&dir, &staging)
            .map_err(|e| format!("could not pack {}: {e}", dir.display()))
    })
    .await?;
    present(&zip)
}

#[cfg(target_os = "ios")]
fn present(zip: &std::path::Path) -> Result<(), String> {
    crate::ios_share::present(zip)
}

#[cfg(not(target_os = "ios"))]
fn present(_zip: &std::path::Path) -> Result<(), String> {
    Err("Sharing an export is only on iPhone and iPad for now".to_owned())
}
