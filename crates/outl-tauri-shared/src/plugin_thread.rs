//! The dedicated plugin thread's event loop + marketplace bridges.
//!
//! Split out of [`crate::plugin_service`] so that module stays focused
//! on the request channel / public handle. Everything here runs on the
//! `outl-plugin-host` thread that owns the (`!Send`) Boa `Context`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use outl_core::hlc::HlcGenerator;
use outl_core::workspace::Workspace;
use outl_plugins::{
    load_installed, plugins_dir, ClientCapabilities, MarketplaceItem, PluginHost, ReadLaterEvent,
    ReadLaterVerdict,
};
use parking_lot::Mutex;
use tracing::warn;

use crate::host::StorageRootProvider;
use crate::plugin_dto::{PluginPageViewDto, PluginRunDto};
use crate::plugin_service::{
    BridgeCommandOutcome, PluginClock, PluginRequest, PluginRunNotifier, ReadLaterCache,
    SyncHooksOutcome,
};
use crate::read_later::Delivery;
use crate::state::ERR_LOADING;

/// Longest the loop sleeps without looking at the clock: bounds how late a
/// timer fires after the machine slept, and how long a freshly opened
/// workspace waits for its first load when nothing else talks to the thread.
const MAX_WAIT: Duration = Duration::from_secs(15);

/// Everything the thread owns besides the request channel.
pub(crate) struct ThreadParams<R> {
    pub(crate) client: &'static str,
    pub(crate) capabilities: fn() -> ClientCapabilities,
    pub(crate) workspace: Arc<Mutex<Option<Workspace>>>,
    pub(crate) storage_root: R,
    pub(crate) hlc: HlcGenerator,
    pub(crate) read_later: ReadLaterCache,
    pub(crate) notifier: PluginRunNotifier,
    pub(crate) clock: PluginClock,
    pub(crate) foreground: Arc<AtomicBool>,
}

/// The plugin thread's event loop. Owns the `PluginHost` (and thus the
/// Boa `Context`) for its entire lifetime — nothing here ever moves the
/// host across a thread boundary.
pub(crate) fn run_plugin_thread<R: StorageRootProvider>(
    rx: Receiver<PluginRequest>,
    params: ThreadParams<R>,
) {
    let ThreadParams {
        client,
        capabilities,
        workspace,
        storage_root,
        hlc,
        read_later,
        notifier,
        clock,
        foreground,
    } = params;
    let mut host = PluginHost::new(capabilities());
    // The root the host loaded plugins against. `None` until the first
    // successful load; re-loads when the provider reports a different
    // root (a desktop workspace swap — mobile's fixed root never does).
    let mut loaded_root: Option<PathBuf> = None;

    let background = Background {
        workspace: &workspace,
        storage_root: &storage_root,
        hlc: &hlc,
        notifier: &notifier,
    };

    loop {
        // Only wait for a due time when a timer could actually run then:
        // while backgrounded (or with no workspace) an overdue schedule
        // would otherwise make `recv_timeout(0)` spin.
        let wait = if timers_may_run(&loaded_root, &foreground, &workspace) {
            host.next_timer_due()
                .map_or(MAX_WAIT, |due| due.saturating_duration_since(clock()))
                .min(MAX_WAIT)
        } else {
            MAX_WAIT
        };
        let req = match rx.recv_timeout(wait) {
            Ok(req) => req,
            Err(RecvTimeoutError::Timeout) => {
                // Also the first load when nothing else talks to the thread
                // (a workspace that opened after the last request).
                if ensure_loaded(
                    &mut host,
                    capabilities,
                    &workspace,
                    &storage_root,
                    &mut loaded_root,
                    &read_later,
                    &clock,
                ) {
                    background.bootstrap(&mut host);
                }
                if timers_may_run(&loaded_root, &foreground, &workspace) {
                    background.timers(&mut host, clock());
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => break,
        };
        // Marketplace requests skip the lazy load (they touch the
        // lockfile / network, not the host); everything else ensures the
        // host is loaded against the current root first.
        match &req {
            PluginRequest::RegistryList { .. }
            | PluginRequest::InstallOfficial { .. }
            | PluginRequest::SetEnabled { .. }
            | PluginRequest::Uninstall { .. } => {}
            _ => {
                if ensure_loaded(
                    &mut host,
                    capabilities,
                    &workspace,
                    &storage_root,
                    &mut loaded_root,
                    &read_later,
                    &clock,
                ) {
                    background.bootstrap(&mut host);
                }
            }
        }
        match req {
            PluginRequest::ListCommands { reply } => {
                let cmds = host.commands().into_iter().map(Into::into).collect();
                let _ = reply.send(cmds);
            }
            PluginRequest::ListKeybindings { reply } => {
                let binds = host
                    .keybindings(client)
                    .into_iter()
                    .map(Into::into)
                    .collect();
                let _ = reply.send(binds);
            }
            PluginRequest::ListToolbar { reply } => {
                let buttons = host
                    .toolbar_buttons(client)
                    .into_iter()
                    .map(Into::into)
                    .collect();
                let _ = reply.send(buttons);
            }
            PluginRequest::RunCommand {
                plugin_id,
                command_id,
                reply,
            } => {
                let result = run_command(
                    &mut host,
                    &workspace,
                    &storage_root,
                    &hlc,
                    &plugin_id,
                    &command_id,
                );
                let _ = reply.send(result);
            }
            PluginRequest::SyncHooks { reply } => {
                let outcome = run_sync_hooks(&mut host, &workspace, &storage_root, &hlc);
                let _ = reply.send(outcome);
            }
            PluginRequest::ListTransformers { reply } => {
                let transformers = host.transformers().into_iter().map(Into::into).collect();
                let _ = reply.send(transformers);
            }
            PluginRequest::TransformBlock {
                plugin_id,
                lang,
                input,
                reply,
            } => {
                // Read-only: `transform_block` runs the plugin's JS
                // against the fence body and never mutates the workspace,
                // so no lock and no re-projection.
                let result = host
                    .transform_block(&plugin_id, &lang, &input)
                    .map(|opt| opt.map(Into::into))
                    .map_err(|e| e.to_string());
                let _ = reply.send(result);
            }
            PluginRequest::RegistryList { reply } => {
                let _ = reply.send(registry_list(&storage_root));
            }
            PluginRequest::InstallOfficial { id, reply } => {
                let result = install_official(&storage_root, &hlc, &id);
                // Force the host to reload so the newly-installed plugin
                // is live on the next request (op-hooks, commands,
                // transformers).
                if result.is_ok() {
                    loaded_root = None;
                    read_later.clear();
                }
                let _ = reply.send(result);
            }
            PluginRequest::SetEnabled { id, enabled, reply } => {
                let result = set_enabled(&storage_root, &id, enabled);
                if result.is_ok() {
                    loaded_root = None;
                    read_later.clear();
                }
                let _ = reply.send(result);
            }
            PluginRequest::Uninstall { id, reply } => {
                let result = uninstall(&storage_root, &id);
                if result.is_ok() {
                    loaded_root = None;
                    read_later.clear();
                }
                let _ = reply.send(result);
            }
            PluginRequest::Reload { reply } => {
                // Drop the loaded host so the next request rebuilds it from the
                // lockfile (picking up a config edit made off-thread).
                loaded_root = None;
                read_later.clear();
                let _ = reply.send(Ok(()));
            }
            PluginRequest::PageView { slug, reply } => {
                let _ = reply.send(page_view(&mut host, &workspace, &slug));
            }
            PluginRequest::BridgeCommand {
                plugin_id,
                slug,
                command,
                args_json,
                reply,
            } => {
                let result = run_bridge_command(
                    &mut host,
                    &workspace,
                    &storage_root,
                    &hlc,
                    BridgeCall {
                        plugin_id: &plugin_id,
                        slug: &slug,
                        command: &command,
                        args_json: &args_json,
                    },
                );
                let _ = reply.send(result);
            }
            PluginRequest::HasReadLaterHandler { reply } => {
                let _ = reply.send(host.has_read_later_handler());
            }
            PluginRequest::ReadLater { event, reply } => {
                let result = run_read_later(&mut host, &workspace, &storage_root, &hlc, &event);
                let _ = reply.send(result);
            }
            PluginRequest::Wake => {
                if timers_may_run(&loaded_root, &foreground, &workspace) {
                    background.timers(&mut host, clock());
                }
            }
        }
    }
}

/// Timers run only with plugins loaded, the app in the foreground and a
/// workspace open.
fn timers_may_run(
    loaded_root: &Option<PathBuf>,
    foreground: &AtomicBool,
    workspace: &Mutex<Option<Workspace>>,
) -> bool {
    loaded_root.is_some() && foreground.load(Ordering::Acquire) && workspace.lock().is_some()
}

/// What a bootstrap or timer run needs, borrowed from the thread.
struct Background<'a, R> {
    workspace: &'a Arc<Mutex<Option<Workspace>>>,
    storage_root: &'a R,
    hlc: &'a HlcGenerator,
    notifier: &'a PluginRunNotifier,
}

impl<R: StorageRootProvider> Background<'_, R> {
    /// Run every bootstrap command, in order. A failing one never stops the
    /// rest.
    fn bootstrap(&self, host: &mut PluginHost) {
        for (plugin, command) in host.bootstrap_commands() {
            self.run(host, &plugin, &command);
        }
    }

    /// Run the timers due at `now`.
    fn timers(&self, host: &mut PluginHost, now: Instant) {
        for (plugin, command) in host.due_timers(now) {
            self.run(host, &plugin, &command);
        }
    }

    /// Run one command nobody is watching: its toasts are logged, never
    /// shown, and the client hears about it only when something changed.
    fn run(&self, host: &mut PluginHost, plugin: &str, command: &str) {
        let dto = match run_command(
            host,
            self.workspace,
            self.storage_root,
            self.hlc,
            plugin,
            command,
        ) {
            Ok(dto) => dto,
            Err(e) => {
                warn!("plugin {plugin} background command {command} failed: {e}");
                return;
            }
        };
        for note in &dto.notifications {
            tracing::info!("plugin {plugin} command {command}: {note}");
        }
        for error in &dto.errors {
            warn!("plugin {plugin} command {command}: {error}");
        }
        if dto.applied > 0 || !dto.errors.is_empty() {
            (self.notifier)(&dto);
        }
    }
}

/// Resolve the provider's current root, erroring when no workspace is
/// open. The marketplace functions live in `outl-plugins` (one owner);
/// these thin wrappers only bridge the provider to the shared `&Path`
/// API.
fn root<R: StorageRootProvider>(storage_root: &R) -> Result<PathBuf, String> {
    storage_root
        .current()
        .ok_or_else(|| "no workspace open".to_string())
}

fn registry_list<R: StorageRootProvider>(storage_root: &R) -> Result<Vec<MarketplaceItem>, String> {
    outl_plugins::marketplace_list(&root(storage_root)?).map_err(|e| e.to_string())
}

fn install_official<R: StorageRootProvider>(
    storage_root: &R,
    hlc: &HlcGenerator,
    id: &str,
) -> Result<String, String> {
    outl_plugins::marketplace_install(&root(storage_root)?, &hlc.actor(), id)
        .map_err(|e| e.to_string())
}

fn set_enabled<R: StorageRootProvider>(
    storage_root: &R,
    id: &str,
    enabled: bool,
) -> Result<(), String> {
    outl_plugins::set_enabled(&root(storage_root)?, id, enabled).map_err(|e| e.to_string())
}

fn uninstall<R: StorageRootProvider>(storage_root: &R, id: &str) -> Result<bool, String> {
    outl_plugins::uninstall(&plugins_dir(&root(storage_root)?), id).map_err(|e| e.to_string())
}

/// Load installed plugins the first time both the root and the workspace
/// are available, or re-load when the root has changed (the user swapped
/// folders on the desktop).
///
/// Best-effort: a workspace not yet open (background opener still
/// running) leaves the host empty and tries again on the next request —
/// loading is deliberately gated on the open workspace because
/// `mark_synced` needs the live op log so pre-existing ops don't fire
/// `onOp` hooks at boot. A per-plugin load failure is logged but never
/// blocks the others.
///
/// Returns `true` when it built a fresh host this call: the caller then
/// runs the bootstrap commands, after the workspace lock is gone.
fn ensure_loaded<R: StorageRootProvider>(
    host: &mut PluginHost,
    capabilities: fn() -> ClientCapabilities,
    workspace: &Arc<Mutex<Option<Workspace>>>,
    storage_root: &R,
    loaded_root: &mut Option<PathBuf>,
    read_later: &ReadLaterCache,
    clock: &PluginClock,
) -> bool {
    let Some(root) = storage_root.current() else {
        return false; // workspace not open yet — retry next request
    };
    if loaded_root.as_ref() == Some(&root) {
        return false; // already loaded against this root
    }
    let guard = workspace.lock();
    let Some(ws) = guard.as_ref() else {
        return false; // opener still running — retry on the next request
    };

    // A (re)load means a brand-new host: after a swap the old one carries
    // the previous workspace's plugins + `last_seen` cursor.
    let mut fresh = PluginHost::new(capabilities());
    let report = load_installed(&mut fresh, &plugins_dir(&root));
    for (id, err) in &report.failed {
        warn!("plugin {id} failed to load: {err}");
    }
    if !report.loaded.is_empty() {
        tracing::info!("loaded {} plugin(s)", report.loaded.len());
    }

    // Mark synced against the live log so pre-existing ops don't fire
    // `onOp` hooks at boot — only ops produced *after* this point should.
    fresh.mark_synced(ws);

    // Start the timer clock at load: the first tick is one interval away,
    // never back to back with the bootstrap.
    fresh.due_timers(clock());

    read_later.set(fresh.has_read_later_handler());
    *host = fresh;
    *loaded_root = Some(root);
    true
}

/// Run a plugin command under the workspace lock, then re-project `.md`
/// if it mutated anything.
fn run_command<R: StorageRootProvider>(
    host: &mut PluginHost,
    workspace: &Arc<Mutex<Option<Workspace>>>,
    storage_root: &R,
    hlc: &HlcGenerator,
    plugin_id: &str,
    command_id: &str,
) -> Result<PluginRunDto, String> {
    let mut guard = workspace.lock();
    let Some(ws) = guard.as_mut() else {
        return Err("workspace_loading".to_string());
    };
    let run = host
        .run_command(ws, hlc, plugin_id, command_id)
        .map_err(|e| e.to_string())?;
    let mut dto: PluginRunDto = run.into();
    if dto.applied > 0 {
        dto.projection_errors = reproject(ws, storage_root);
    }
    Ok(dto)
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
fn page_view(
    host: &mut PluginHost,
    workspace: &Arc<Mutex<Option<Workspace>>>,
    slug: &str,
) -> Option<PluginPageViewDto> {
    let entries = host.page_views();
    if entries.is_empty() {
        return None; // the common case: no lock, no page lookup
    }
    let guard = workspace.lock();
    let ws = guard.as_ref()?;
    let page_type = page_type_of(ws, slug)?;
    for entry in entries.into_iter().filter(|e| e.page_type == page_type) {
        match host.render_page_view(ws, &entry.plugin_id, slug) {
            Ok(Some(view)) => return Some(PluginPageViewDto::new(entry, view)),
            Ok(None) => {}
            Err(e) => warn!("plugin {} page view failed: {e}", entry.plugin_id),
        }
    }
    None
}

/// A bridge message's arguments, as the webview sent them.
struct BridgeCall<'a> {
    plugin_id: &'a str,
    slug: &'a str,
    command: &'a str,
    args_json: &'a str,
}

/// Run a bridge command under the workspace lock, re-project `.md` if it
/// mutated anything, and wrap the re-rendered view.
fn run_bridge_command<R: StorageRootProvider>(
    host: &mut PluginHost,
    workspace: &Arc<Mutex<Option<Workspace>>>,
    storage_root: &R,
    hlc: &HlcGenerator,
    call: BridgeCall<'_>,
) -> Result<BridgeCommandOutcome, String> {
    let mut guard = workspace.lock();
    let Some(ws) = guard.as_mut() else {
        return Err("workspace_loading".to_string());
    };
    let outcome = host
        .run_bridge_command(
            ws,
            hlc,
            call.plugin_id,
            call.slug,
            call.command,
            call.args_json,
        )
        .map_err(|e| e.to_string())?;
    let mut run: PluginRunDto = outcome.run.into();
    if run.applied > 0 {
        run.projection_errors = reproject(ws, storage_root);
    }
    let page_type = page_type_of(ws, call.slug);
    let view = outcome.view.and_then(|view| {
        let entry = host
            .page_views()
            .into_iter()
            .find(|e| e.plugin_id == call.plugin_id && Some(&e.page_type) == page_type.as_ref())?;
        Some(PluginPageViewDto::new(entry, view))
    });
    Ok(BridgeCommandOutcome { run, view })
}

/// Hand a prepared capture to the read-later plugins and re-project what
/// they wrote. The projection failures are logged, not returned: the
/// capture was handled and its file is going away either way.
fn run_read_later<R: StorageRootProvider>(
    host: &mut PluginHost,
    workspace: &Arc<Mutex<Option<Workspace>>>,
    storage_root: &R,
    hlc: &HlcGenerator,
    event: &ReadLaterEvent,
) -> Result<Delivery, String> {
    let mut guard = workspace.lock();
    let Some(ws) = guard.as_mut() else {
        return Err(ERR_LOADING.to_string());
    };
    let before = ws.log().len();
    let dispatched = host
        .dispatch_read_later(ws, hlc, event)
        .map_err(|e| e.to_string());
    // Whatever the verdict, and before the `?`: a hook whose writes were
    // only partly applied answers `Fallback` with part of its work already
    // in the op log, and the `.md` has to agree with the log.
    if ws.log().len() != before {
        for failure in reproject(ws, storage_root) {
            warn!(
                "markdown projection failed after read-later: {}",
                failure.error
            );
        }
    }
    let verdict = dispatched?;
    // One pass over the tree, once per declined capture, never polled. Asked
    // after the hook ran, because a partial write may now mention the asset.
    let asset_in_use = verdict == ReadLaterVerdict::Fallback
        && event
            .asset_path
            .as_deref()
            .is_some_and(|rel| outl_actions::asset::is_asset_referenced(ws, rel));
    Ok(Delivery {
        verdict,
        asset_in_use,
    })
}

/// Dispatch the `onOp` sweep under the workspace lock, re-projecting if a
/// hook mutated the workspace. Returns the intents applied + any
/// `ui-render` views the hooks emitted.
fn run_sync_hooks<R: StorageRootProvider>(
    host: &mut PluginHost,
    workspace: &Arc<Mutex<Option<Workspace>>>,
    storage_root: &R,
    hlc: &HlcGenerator,
) -> SyncHooksOutcome {
    let mut guard = workspace.lock();
    let Some(ws) = guard.as_mut() else {
        return SyncHooksOutcome::default();
    };
    match host.sync_hooks(ws, hlc) {
        Ok(run) => {
            let projection_errors = if run.applied > 0 {
                reproject(ws, storage_root)
            } else {
                Vec::new()
            };
            SyncHooksOutcome {
                applied: run.applied,
                views: run.views,
                projection_errors,
            }
        }
        Err(e) => {
            warn!("plugin op-hook sweep failed: {e}");
            SyncHooksOutcome::default()
        }
    }
}

/// Re-project every page's `.md` after a plugin mutated the in-memory
/// workspace.
///
/// A plugin's intents land in the op log via `outl-actions` →
/// `Workspace::apply`, but **don't** touch the `.md` projection on their
/// own. A plugin can mutate any page (`archive-done` moves blocks to a
/// *different* page), so we render every page from the workspace
/// (`apply_all_pages_md`) — the same "we don't know which pages moved"
/// path the TUI uses. A failure is returned separately from the successful
/// mutation so callers can surface it without claiming the op-log write failed.
fn reproject<R: StorageRootProvider>(
    ws: &Workspace,
    storage_root: &R,
) -> Vec<crate::state::ProjectionFailure> {
    let Some(root) = storage_root.current() else {
        return vec![crate::state::ProjectionFailure {
            path: None,
            md_ahead_of_log: None,
            error: "markdown projection skipped: no workspace storage root is available".into(),
        }];
    };
    outl_actions::apply_all_pages_md(ws, &root)
        .failures
        .into_iter()
        .map(|failure| {
            crate::state::ProjectionFailure::from_error_at(Some(&failure.path), &failure.error)
        })
        .collect()
}
