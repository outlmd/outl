//! Workspace lifecycle commands: pick / current / reload / stats.

use std::path::{Path, PathBuf};

use tauri::{Emitter, State};
use tracing::warn;

use crate::fs_watcher;
use crate::helpers::storage_root_or_err;
use crate::settings::{self, Settings};
use crate::state::{AppState, WorkspaceSummary};
use crate::workspace_open::{open_workspace_at, spawn_background_reconcile};
use outl_tauri_shared::workspace_reload::reload_workspace_into;

/// Pick a directory as the active workspace.
///
/// Frontend calls this after the user accepts a path from the
/// `@tauri-apps/plugin-dialog` file picker. The path is validated
/// (directories created if missing), the workspace is opened, and the
/// choice is persisted in `settings.json` so subsequent launches skip
/// the picker.
///
/// Emits `workspace-ready` when the swap is complete so the frontend
/// can render the outline.
#[tauri::command]
pub(crate) fn set_workspace(
    path: String,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let path = PathBuf::from(&path);
    let lru_cap = outl_config::load().storage.lru_cap;
    // `open_workspace_at` owns the lock slot: it releases the guards
    // of the workspace being replaced (including a re-pick of this very
    // root) and installs the new ones only once the open succeeded.
    let workspace = open_workspace_at(
        state.hlc.actor(),
        &state.hlc,
        &path,
        lru_cap,
        &state.workspace_guards,
        &state.backup_root,
    )
    .map_err(|e| format!("open workspace at {}: {e}", path.display()))?;

    *state.workspace.lock() = Some(workspace);
    *state.storage_root.lock() = Some(path.clone());
    // The latch is for the boot opener's waiters, but a switch is also
    // a workspace becoming available, and `state.rs` documents both as
    // publishers. Idempotent.
    state.workspace_ready.publish();
    // Re-persist the boot cache for the workspace we just opened.
    //
    // `boot()` deliberately no longer writes one, and the first-paint
    // gate only carries the job for the **boot** opener — so without
    // this a switch left nothing writing a snapshot for the whole
    // session. On a 722k-op graph with no usable snapshot that means
    // the next launch full-replays the entire log, which is the
    // unbounded-delta regression `snapshot_refresh_due` exists to close.
    //
    // Off-thread because the body build takes the workspace mutex and
    // the window is already painted: a switch must not freeze it.
    {
        let slot = state.workspace.clone();
        let spawned = std::thread::Builder::new()
            .name("outl-snapshot-after-switch".to_string())
            .spawn(move || {
                outl_tauri_shared::workspace_open::snapshot_after_first_paint(&slot);
            });
        if let Err(e) = spawned {
            warn!("snapshot refresh after workspace switch did not start: {e}");
        }
    }
    // Undo snapshots belong to the previous workspace.
    state.history.lock().clear();
    // As does the backlinks index — drop it so the next `page_backlinks`
    // rebuilds against the new workspace.
    outl_tauri_shared::commit::invalidate_backlink_index(state.inner());

    // (Re)start the FS watcher for the new root. Dropping the
    // previous handle inside `swap_watcher` stops watching the
    // old directory.
    match fs_watcher::start_watcher(&path, state.hlc.actor(), app.clone()) {
        Ok(handle) => fs_watcher::swap_watcher(&state.fs_watcher, Some(handle)),
        Err(e) => warn!("fs watcher failed to start for {}: {e}", path.display()),
    }

    // Persist the choice. Failure is logged but not fatal — the
    // workspace is open in memory and the user can keep working. One
    // failure is a refusal: `outl_config::save` will not write over a
    // `config.toml` that failed to parse (issue #284), so the cost is the
    // next launch opening the previous workspace instead of this one. The
    // user-facing report of an unreadable config is `outl doctor`; this
    // path only logs.
    {
        let mut s = state.settings.lock();
        s.last_workspace = Some(path.clone());
        // Nothing calendar-related changed here, so `current` is the cache itself.
        let current = s.clone();
        if let Err(e) = settings::save(&state.app_config_dir, &mut s, &current) {
            warn!("could not persist last_workspace: {e}");
        }
    }

    if let Err(e) = app.emit("workspace-ready", ()) {
        warn!("emit workspace-ready: {e}");
    }

    // Re-bind the iroh transport to the new root (best-effort, gated on
    // `[sync] transport = "iroh"`). Shut down any transport bound to the
    // previous workspace first so its background runtime stops. The
    // `notify` watcher (restarted above) keeps covering detection
    // regardless of whether iroh comes up.
    if let Some(prev) = state.iroh_transport.lock().take() {
        prev.shutdown();
    }
    // Drop the stale concrete pairing handle too — it points at the now
    // shut-down transport. `wire_iroh_transport` republishes a fresh one.
    *state.iroh_pairing.lock() = None;
    crate::iroh_sync::wire_iroh_transport(
        &state.iroh_transport,
        &state.iroh_pairing,
        path.clone(),
        state.hlc.actor(),
        app.clone(),
    );

    // Background reconcile: scan + reconcile so the user can start
    // editing today's journal while legacy `.md` files (vim-authored,
    // peer-pushed without sidecar, fixture imports) materialise into
    // the workspace tree behind the scenes. Same policy the boot
    // opener uses — single source of truth in `spawn_background_reconcile`.
    spawn_background_reconcile(
        state.workspace.clone(),
        path,
        state.hlc.clone(),
        app.clone(),
    );
    Ok(())
}

/// "Try again" on the boot failure screen: reopen the folder the boot
/// opener could not.
///
/// Not `set_workspace` directly, because that one is the picker's and
/// creates the folder when it is missing. A retry on a folder that is
/// gone would then open an empty workspace at the old path and point
/// `last_workspace` at it, looking like the user's notes were wiped.
/// Here a missing folder is refused with the same sentence the boot
/// opener used, and a present one goes through the full switch.
#[tauri::command]
pub(crate) fn retry_workspace_open(
    path: String,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    retry_target(&path)?;
    set_workspace(path, app, state)
}

/// The folder a retry may open, or the reason it may not.
fn retry_target(path: &str) -> Result<(), String> {
    let path = Path::new(path);
    if path.exists() {
        Ok(())
    } else {
        Err(crate::workspace_open::missing_folder_failure(path).reason)
    }
}

/// Returns the currently active workspace path, or `null` when the
/// user hasn't picked one yet.
#[tauri::command]
pub(crate) fn current_workspace(state: State<'_, AppState>) -> Option<String> {
    state
        .storage_root
        .lock()
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned())
}

/// Block / op counts and readiness for the frontend's boot gate.
///
/// **Deliberately synchronous and infallible.** The body is O(1) —
/// `node_count()` is a `len()` on a collection and `total_ops()` answers
/// from the persisted offset index — so unlike the rest of the surface
/// there is no work here to move off the IPC thread. Its only cost is
/// the wait on the workspace mutex, and the fix for that is to stop
/// holding the mutex for seconds (see `outl_tauri_shared::offload`), not
/// to move the waiting.
///
/// It stays fallible-*free* on purpose: `App.tsx` gates first paint on
/// this call in a `try/finally` with no `catch`, so a rejected promise
/// would drop a user with a perfectly fine workspace back on the
/// picker. An index read that *does* fail falls back to the resident
/// `log().len()` — a smaller number, never a broken boot.
///
/// Making it `async` is also not free: Tauri requires an async command
/// with a reference input (`State<'_, _>`) to return a `Result`, so it
/// would change this command's wire shape — the same rejected-promise
/// hazard, for a wait that is already short.
#[tauri::command]
pub(crate) fn workspace_stats(state: State<'_, AppState>) -> WorkspaceSummary {
    let calendar = state.calendar.lock().clone();
    let guard = state.workspace.lock();
    let storage_root = state
        .storage_root
        .lock()
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    match guard.as_ref() {
        Some(ws) => WorkspaceSummary {
            blocks: ws.tree().node_count(),
            ops: ws.total_ops().unwrap_or_else(|e| {
                tracing::warn!("total_ops failed ({e}); reporting the resident log");
                ws.log().len()
            }),
            actor: ws.actor.to_string(),
            storage_root,
            ready: true,
            week_start: calendar.week_start,
            journal_title_format: calendar.journal_title_format,
        },
        None => WorkspaceSummary {
            blocks: 0,
            ops: 0,
            actor: state.hlc.actor().to_string(),
            storage_root,
            ready: false,
            week_start: calendar.week_start,
            journal_title_format: calendar.journal_title_format,
        },
    }
}

/// Return the current settings (vim_mode, theme, font_size,
/// last_workspace). Frontend uses this to hydrate the SettingsModal.
#[tauri::command]
pub(crate) fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings.lock().clone()
}

/// Replace the entire settings struct and persist atomically. Use
/// this over per-field setters so the frontend can edit a draft and
/// commit in one round-trip.
#[tauri::command]
pub(crate) fn update_settings(
    next: Settings,
    state: State<'_, AppState>,
) -> Result<Settings, String> {
    let mut guard = state.settings.lock();
    // A changed value is checked before anything is written (see
    // `validate_calendar_change`).
    settings::validate_calendar_change(&next, &guard)?;
    let current = guard.clone();
    // `managed` and `config_path` are not client-editable: pin them to the
    // backend's verdicts so a save can't clear the notice out of app state, and
    // so the reply the frontend rehydrates from carries the real values.
    let mut next = next;
    next.managed = outl_config::managed();
    next.config_path = guard.config_path.clone();
    *guard = next;
    settings::save(&state.app_config_dir, &mut guard, &current)
        .map_err(|e| format!("save settings: {e}"))?;
    // Cheap and always: the wire value is a plain string, and `workspace_stats`
    // must never bring the boot value back after a save.
    state.calendar.lock().week_start = settings::parse_week_start(&guard.week_start);
    // Compared after the save: a field kept from disk can differ from the cache
    // even when the user did not touch it.
    if guard.journal_title_format.trim() != current.journal_title_format.trim() {
        // `from_config` is the checked read (and drops an invalid pattern
        // with a warning), the same one boot uses.
        state.calendar.lock().journal_title_format = outl_actions::JournalTitleFormat::from_config(
            Some(guard.journal_title_format.trim()).filter(|f| !f.is_empty()),
        )
        .map(|f| f.pattern().to_owned());
    }
    Ok(guard.clone())
}

/// Reload the workspace from disk after a peer change. Called by the
/// frontend whenever the `peer-ops-changed` Tauri event fires.
///
/// The replay itself, and the rule for when its result may be published,
/// live in `outl_tauri_shared::workspace_reload` — mobile runs the same
/// two. What stays here is the desktop's own tail: the `.md` reconcile
/// pass (`app` is passed in only so that background thread can emit
/// `workspace-reconciled` on completion).
#[tauri::command]
pub(crate) async fn reload_workspace(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let root = storage_root_or_err(state.inner())?;
    reload_workspace_into(state.inner()).await?;
    // Same split as `set_workspace` and the boot opener — reconcile
    // legacy / peer-pushed `.md` files in the background so the
    // frontend doesn't wait.
    // Idempotent: pages already materialised become no-ops inside
    // `reconcile_md` via the
    // `last_synced_hash == md_hash && pipeline_version >= CURRENT_PIPELINE_VERSION`
    // short-circuit.
    spawn_background_reconcile(state.workspace.clone(), root, state.hlc.clone(), app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A retry that went through `set_workspace` alone would
    /// `create_dir_all` the gone folder and open an empty workspace
    /// where the user's notes used to be. It must refuse instead.
    #[test]
    fn a_retry_on_a_missing_folder_refuses_instead_of_creating_it() {
        let dir = tempfile::tempdir().expect("tempdir");
        let gone = dir.path().join("moved-away");
        let err = retry_target(&gone.display().to_string()).expect_err("must refuse");
        assert!(err.contains("no longer exists"), "{err}");
        assert!(!gone.exists(), "the retry created the folder");
    }

    #[test]
    fn a_retry_on_a_folder_that_is_back_goes_ahead() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().display().to_string();
        assert_eq!(retry_target(&path), Ok(()));
    }
}
