//! The plugin thread's runs against the workspace.
//!
//! Every run is the same three beats, and the workspace lock is held for the
//! first and the last only:
//!
//! 1. **snapshot**, under the lock: copy out what the JS will read.
//! 2. **run**, no lock: the JS and whatever HTTP it waits on. The webview and
//!    every other command keep working meanwhile, and the user can edit.
//! 3. **apply**, under the lock: the host skips an intent whose target the user
//!    changed in between, applies the rest in one batch, and hands back the
//!    pages it touched.
//!
//! Then the touched pages are re-projected, one lock per page, and the reply
//! goes out.
//!
//! A run is only applied to the workspace it was snapshotted from. The
//! workspace carries its root, and a swap (the user opened another folder)
//! changes it; a peer reload (`publish_replayed`) keeps it, so a reload mid-run
//! does not abandon the run. A swapped or closed workspace abandons the run
//! with an error and nothing is written. The root is read off the workspace
//! itself, never off the storage-root slot: `set_workspace` publishes the
//! workspace before it publishes the root, so that slot can lag by a step.

use std::path::PathBuf;
use std::sync::Arc;

use outl_core::hlc::HlcGenerator;
use outl_core::id::NodeId;
use outl_core::workspace::Workspace;
use outl_plugins::{
    PendingTurn, PluginHost, PluginRun, ReadLaterEvent, ReadLaterVerdict, TurnSnapshot,
};
use parking_lot::Mutex;
use tracing::warn;

use crate::host::StorageRootProvider;
use crate::plugin_dto::{PluginPageViewDto, PluginRunDto, PluginUndo};
use crate::plugin_service::{BridgeCommandOutcome, SyncHooksOutcome};
use crate::read_later::Delivery;
use crate::state::{ProjectionFailure, ERR_LOADING};

type Slot = Arc<Mutex<Option<Workspace>>>;

/// What the workspace looked like to the apply slice: the run, the root it
/// ran against, and the undo renders.
struct Applied {
    run: PluginRun,
    root: Option<PathBuf>,
    undo: Option<PluginUndo>,
}

const ERR_SWAPPED: &str = "the workspace changed while the plugin ran; nothing it did was applied";

/// Snapshot under a short lock.
fn capture(workspace: &Slot) -> Result<TurnSnapshot, String> {
    let guard = workspace.lock();
    let ws = guard.as_ref().ok_or_else(|| ERR_LOADING.to_string())?;
    Ok(TurnSnapshot::capture(ws))
}

/// The apply slice: refuse a workspace that is not the one the turn was
/// snapshotted from, otherwise apply it, rendering the on-screen `page` right
/// before and right after for the undo step.
fn apply(
    host: &mut PluginHost,
    workspace: &Slot,
    hlc: &HlcGenerator,
    pending: PendingTurn,
    page: Option<NodeId>,
) -> Result<Applied, String> {
    let mut guard = workspace.lock();
    let Some(ws) = guard.as_mut() else {
        host.abandon_turn(pending);
        return Err(ERR_LOADING.to_string());
    };
    if ws.root.as_deref() != pending.root() {
        host.abandon_turn(pending);
        return Err(ERR_SWAPPED.to_string());
    }
    let before = page.map(|p| (p, outl_actions::render_page_md(ws, p)));
    let run = host.apply_turn(ws, hlc, pending);
    Ok(finish_apply(ws, run, before))
}

fn finish_apply(ws: &Workspace, run: PluginRun, before: Option<(NodeId, String)>) -> Applied {
    let undo = match before {
        Some((page, before)) if run.applied > 0 => Some(PluginUndo {
            page,
            before,
            after: outl_actions::render_page_md(ws, page),
        }),
        _ => None,
    };
    Applied {
        run,
        root: ws.root.clone(),
        undo,
    }
}

/// Run a plugin command: snapshot, JS with no lock, apply, re-project.
pub(super) fn run_command<R: StorageRootProvider>(
    host: &mut PluginHost,
    workspace: &Slot,
    storage_root: &R,
    hlc: &HlcGenerator,
    plugin_id: &str,
    command_id: &str,
    page: Option<NodeId>,
) -> Result<PluginRunDto, String> {
    let snapshot = capture(workspace)?;
    let pending = host
        .run_command_turn(snapshot, plugin_id, command_id, None)
        .map_err(|e| e.to_string())?;
    let applied = apply(host, workspace, hlc, pending, page)?;
    Ok(into_dto(applied, workspace, storage_root))
}

/// The run as the wire shape, with the touched pages re-projected.
fn into_dto<R: StorageRootProvider>(
    applied: Applied,
    workspace: &Slot,
    storage_root: &R,
) -> PluginRunDto {
    let Applied { run, root, undo } = applied;
    let projection_errors = reproject(workspace, storage_root, root, &run.touched_pages);
    let mut dto: PluginRunDto = run.into();
    dto.projection_errors = projection_errors;
    dto.undo = undo;
    dto
}

/// The page's `type::`, lowercased, read straight off its node.
///
/// This is what lets [`page_view`] skip the page snapshot for every page
/// that is not a view: the plugin host's own snapshot reads the same key
/// the same way (`type`, case-insensitive, a single value), so the two
/// have to agree on it.
fn page_type_of(ws: &Workspace, slug: &str) -> Option<String> {
    use outl_core::property::PropValue;
    let page = outl_actions::page::find_by_slug(ws, slug)?;
    let (_, value) = ws
        .tree()
        .properties_of(page)
        .find(|(key, _)| key.eq_ignore_ascii_case("type"))?;
    match value {
        PropValue::Text(s) | PropValue::PageRef(s) | PropValue::Tag(s) => {
            let ty = s.trim().to_lowercase();
            (!ty.is_empty()).then_some(ty)
        }
        PropValue::List(_) => None,
    }
}

/// Render `slug` through the first plugin that declared a view for its
/// type. A failing plugin is logged and skipped: a page always opens.
pub(super) fn page_view(
    host: &mut PluginHost,
    workspace: &Slot,
    slug: &str,
) -> Option<PluginPageViewDto> {
    let entries = host.page_views();
    if entries.is_empty() {
        return None; // the common case: no lock, no page lookup
    }
    let page_type = {
        let guard = workspace.lock();
        page_type_of(guard.as_ref()?, slug)?
    };
    for entry in entries.into_iter().filter(|e| e.page_type == page_type) {
        match render_view(host, workspace, &entry.plugin_id, slug) {
            Ok(Some(view)) => return Some(PluginPageViewDto::new(entry, view)),
            Ok(None) => {}
            Err(e) => warn!("plugin {} page view failed: {e}", entry.plugin_id),
        }
    }
    None
}

/// One page view turn: a short snapshot, the JS with no lock. A view has no
/// apply step, so its `ctx.storage` writes persist at once.
fn render_view(
    host: &mut PluginHost,
    workspace: &Slot,
    plugin_id: &str,
    slug: &str,
) -> Result<Option<outl_plugins::PageViewResult>, String> {
    let snapshot = {
        let guard = workspace.lock();
        let Some(ws) = guard.as_ref() else {
            return Ok(None);
        };
        host.snapshot_page_view(ws, plugin_id, slug)
            .map_err(|e| e.to_string())?
    };
    match snapshot {
        Some(snapshot) => host.run_page_view_turn(snapshot).map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

/// A bridge message's arguments, as the webview sent them.
pub(super) struct BridgeCall<'a> {
    pub(super) plugin_id: &'a str,
    pub(super) slug: &'a str,
    pub(super) command: &'a str,
    pub(super) args_json: &'a str,
}

/// Run a bridge command, re-project what it touched, and re-render the view.
/// `PluginHost::check_bridge_command` owns every check on the arguments.
pub(super) fn run_bridge_command<R: StorageRootProvider>(
    host: &mut PluginHost,
    workspace: &Slot,
    storage_root: &R,
    hlc: &HlcGenerator,
    call: BridgeCall<'_>,
    page: Option<NodeId>,
) -> Result<BridgeCommandOutcome, String> {
    let args = host
        .check_bridge_command(call.plugin_id, call.command, call.args_json)
        .map_err(|e| e.to_string())?;
    let snapshot = capture(workspace)?;
    let pending = host
        .run_command_turn(snapshot, call.plugin_id, call.command, args.as_ref())
        .map_err(|e| e.to_string())?;
    let applied = apply(host, workspace, hlc, pending, page)?;
    let mut run = into_dto(applied, workspace, storage_root);

    // The view is its own lock slice after the apply, so it shows the page as
    // the command left it plus whatever the user typed meanwhile.
    let page_type = workspace
        .lock()
        .as_ref()
        .and_then(|ws| page_type_of(ws, call.slug));
    let view = match render_view(host, workspace, call.plugin_id, call.slug) {
        Ok(view) => view.and_then(|view| {
            let entry = host.page_views().into_iter().find(|e| {
                e.plugin_id == call.plugin_id && Some(&e.page_type) == page_type.as_ref()
            })?;
            Some(PluginPageViewDto::new(entry, view))
        }),
        Err(e) => {
            // The command already ran and landed; losing its reply over a view
            // that failed to draw would hide that.
            run.errors
                .push(format!("{}: page view failed: {e}", call.plugin_id));
            None
        }
    };
    Ok(BridgeCommandOutcome { run, view })
}

/// Hand a prepared capture to the read-later plugins and re-project what
/// they wrote. The projection failures are logged, not returned: the
/// capture was handled and its file is going away either way.
pub(super) fn run_read_later<R: StorageRootProvider>(
    host: &mut PluginHost,
    workspace: &Slot,
    storage_root: &R,
    hlc: &HlcGenerator,
    event: &ReadLaterEvent,
) -> Result<Delivery, String> {
    let snapshot = capture(workspace)?;
    let pending = host
        .run_read_later_turn(snapshot, event)
        .map_err(|e| e.to_string())?;

    let (verdict, run, root, asset_in_use) = {
        let mut guard = workspace.lock();
        let Some(ws) = guard.as_mut() else {
            host.abandon_turn(pending);
            return Err(ERR_LOADING.to_string());
        };
        if ws.root.as_deref() != pending.root() {
            host.abandon_turn(pending);
            return Err(ERR_SWAPPED.to_string());
        }
        let (verdict, run) = host.apply_read_later(ws, hlc, pending);
        // One pass over the tree, once per declined capture, never polled.
        // Asked after the hook ran, because a partial write may now mention
        // the asset.
        let asset_in_use = verdict == ReadLaterVerdict::Fallback
            && event
                .asset_path
                .as_deref()
                .is_some_and(|rel| outl_actions::asset::is_asset_referenced(ws, rel));
        (verdict, run, ws.root.clone(), asset_in_use)
    };
    // Whatever the verdict: a hook whose writes were only partly applied
    // answers `Fallback` with part of its work already in the op log, and the
    // `.md` has to agree with the log.
    for failure in reproject(workspace, storage_root, root, &run.touched_pages) {
        warn!(
            "markdown projection failed after read-later: {}",
            failure.error
        );
    }
    Ok(Delivery {
        verdict,
        asset_in_use,
    })
}

/// Dispatch the `onOp` sweep: a snapshot of the ops under the lock, the hooks
/// with none, then the apply. Returns the intents applied and any
/// `ui-render` views the hooks emitted.
pub(super) fn run_sync_hooks<R: StorageRootProvider>(
    host: &mut PluginHost,
    workspace: &Slot,
    storage_root: &R,
    hlc: &HlcGenerator,
    page: Option<NodeId>,
) -> SyncHooksOutcome {
    let sweep = {
        let guard = workspace.lock();
        let Some(ws) = guard.as_ref() else {
            return SyncHooksOutcome::default();
        };
        host.snapshot_hooks(ws)
    };
    let Some(sweep) = sweep else {
        return SyncHooksOutcome::default();
    };
    let pending = host.run_hooks_turn(sweep);
    match apply(host, workspace, hlc, pending, page) {
        Ok(applied) => {
            let dto = into_dto(applied, workspace, storage_root);
            for error in &dto.errors {
                warn!("plugin op-hook: {error}");
            }
            SyncHooksOutcome {
                applied: dto.applied,
                views: dto.views,
                projection_errors: dto.projection_errors,
                undo: dto.undo,
            }
        }
        Err(e) => {
            warn!("plugin op-hook sweep abandoned: {e}");
            SyncHooksOutcome::default()
        }
    }
}

/// Re-project the pages a plugin run touched after it mutated the in-memory
/// workspace.
///
/// A plugin's intents land in the op log via `outl-actions` →
/// `Workspace::apply`, but **don't** touch the `.md` projection on their own.
/// The host reports which pages the run changed (`touched_pages`, which
/// includes a block's source page when it moved elsewhere), so only those are
/// written, each under its own workspace lock so a keystroke is never queued
/// behind the whole batch. A page the user trashed meanwhile is skipped (its
/// `.md` is not resurrected), and the pass stops if the workspace is no longer
/// the one the run applied to. A refusal of the guarded writer is returned
/// separately from the successful mutation so callers can surface it without
/// claiming the op-log write failed.
fn reproject<R: StorageRootProvider>(
    workspace: &Slot,
    storage_root: &R,
    applied_root: Option<PathBuf>,
    pages: &[NodeId],
) -> Vec<ProjectionFailure> {
    if pages.is_empty() {
        return Vec::new();
    }
    let Some(root) = applied_root.clone().or_else(|| storage_root.current()) else {
        return vec![ProjectionFailure {
            path: None,
            md_ahead_of_log: None,
            error: "markdown projection skipped: no workspace storage root is available".into(),
        }];
    };
    let mut failures = Vec::new();
    for &page in pages {
        let guard = workspace.lock();
        let Some(ws) = guard.as_ref() else { break };
        if ws.root != applied_root {
            break;
        }
        failures.extend(
            outl_actions::apply_pages_md(ws, &root, &[page])
                .failures
                .into_iter()
                .map(|failure| {
                    ProjectionFailure::from_error_at(Some(&failure.path), &failure.error)
                }),
        );
    }
    failures
}

#[cfg(test)]
mod tests;
