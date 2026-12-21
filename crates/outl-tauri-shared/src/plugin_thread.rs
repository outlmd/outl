//! The dedicated plugin thread's event loop + marketplace bridges.
//!
//! Split out of [`crate::plugin_service`] so that module stays focused
//! on the request channel / public handle. Everything here runs on the
//! `outl-plugin-host` thread that owns the (`!Send`) Boa `Context`.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;

use outl_core::hlc::HlcGenerator;
use outl_core::workspace::Workspace;
use outl_plugins::health::HealthStore;
use outl_plugins::watch::TurnWatch;
use outl_plugins::{
    load_installed, plugins_dir, ClientCapabilities, MarketplaceItem, Permission, PluginHost,
    UpdateOutcome,
};
use parking_lot::Mutex;
use tracing::warn;

use crate::host::StorageRootProvider;
use crate::plugin_dto::PluginRunDto;
use crate::plugin_service::{
    Activity, Envelope, PluginClock, PluginLimits, PluginRequest, PluginRunNotifier, ReadLaterCache,
};

mod background;
mod runs;
use background::{timers_may_run, Background};
use runs::BridgeCall;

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
    pub(crate) activity: Arc<Activity>,
    pub(crate) limits: Arc<PluginLimits>,
}

/// Builds a host the way every (re)load needs one: the client's capabilities,
/// every turn published to the watch, and any budget a test shrank.
struct HostFactory {
    capabilities: fn() -> ClientCapabilities,
    watch: TurnWatch,
    limits: Arc<PluginLimits>,
}

impl HostFactory {
    fn build(&self) -> PluginHost {
        let mut host = PluginHost::new((self.capabilities)());
        host.set_turn_watch(self.watch.clone());
        host.set_health(self.limits.health.clone());
        for (kind, budget) in &self.limits.budgets {
            host.set_turn_budget(*kind, *budget);
        }
        host
    }
}

/// The plugin thread's event loop. Owns the `PluginHost` (and thus the
/// Boa `Context`) for its entire lifetime — nothing here ever moves the
/// host across a thread boundary.
pub(crate) fn run_plugin_thread<R: StorageRootProvider>(
    rx: Receiver<Envelope>,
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
        activity,
        limits,
    } = params;
    let hosts = HostFactory {
        capabilities,
        watch: activity.watch.clone(),
        limits,
    };
    // Once per process, before the first plugin loads: a turn marker the last
    // process left behind is a crash, and the user is told which plugin it was.
    hosts.limits.health.startup_scan();
    let mut host = hosts.build();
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
    // A fresh load is always followed by bootstrap, so the pair has one
    // spelling no caller can split.
    let load = |host: &mut PluginHost, loaded_root: &mut Option<PathBuf>| {
        let fresh = ensure_loaded(
            host,
            &hosts,
            &workspace,
            &storage_root,
            loaded_root,
            &read_later,
            &clock,
        );
        if fresh {
            tell_about_the_last_crash(&hosts.limits.health, &notifier);
            background.bootstrap(host);
        }
    };

    loop {
        // One request that panics (a provider, the host's own code) must not end
        // the thread: every plugin runs here, and a dead thread is every plugin
        // gone at once. The request's reply channel drops with the unwind, so its
        // caller gets its usual "did not reply" and the next request is served.
        let step = catch_unwind(AssertUnwindSafe(|| {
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
            let Envelope { request: req, gate } = match rx.recv_timeout(wait) {
                Ok(envelope) => envelope,
                Err(RecvTimeoutError::Timeout) => {
                    // Also the first load when nothing else talks to the thread
                    // (a workspace that opened after the last request).
                    load(&mut host, &mut loaded_root);
                    if timers_may_run(&loaded_root, &foreground, &workspace) {
                        background.timers(&mut host, clock());
                    }
                    return Flow::Next;
                }
                Err(RecvTimeoutError::Disconnected) => return Flow::Stop,
            };
            let _working = activity.begin_request(&req);
            // Marketplace requests skip the lazy load (they touch the
            // lockfile / network, not the host); everything else ensures the
            // host is loaded against the current root first.
            match &req {
                PluginRequest::RegistryList { .. }
                | PluginRequest::InstallOfficial { .. }
                | PluginRequest::Update { .. }
                | PluginRequest::SetEnabled { .. }
                | PluginRequest::Uninstall { .. } => {}
                _ => load(&mut host, &mut loaded_root),
            }
            // Claimed only now, after a load that can run a plugin's bootstrap
            // for minutes: a caller that stopped waiting meanwhile has
            // cancelled, and its request must not run afterwards.
            if !gate.claim() {
                return Flow::Next;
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
                    page,
                    reply,
                } => {
                    let result = runs::run_command(
                        &mut host,
                        &workspace,
                        &storage_root,
                        &hlc,
                        &plugin_id,
                        &command_id,
                        page,
                    );
                    let _ = reply.send(result);
                }
                PluginRequest::SyncHooks { page, reply } => {
                    let outcome =
                        runs::run_sync_hooks(&mut host, &workspace, &storage_root, &hlc, page);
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
                    let _ = reply.send(registry_list(&storage_root, &hosts.limits.health));
                }
                PluginRequest::InstallOfficial { id, reply } => {
                    let result = install_official(&storage_root, &hlc, &id);
                    // Force the host to reload so the newly-installed plugin
                    // is live on the next request (op-hooks, commands,
                    // transformers).
                    if result.is_ok() {
                        // A new version is not the old one: its stops and its
                        // pause stay behind.
                        hosts.limits.health.forget(&id);
                        loaded_root = None;
                        read_later.clear();
                    }
                    let _ = reply.send(result);
                }
                PluginRequest::Update {
                    id,
                    approved,
                    reply,
                } => {
                    let result = update(&storage_root, &hlc, &id, &approved);
                    if matches!(result, Ok(UpdateOutcome::Updated { .. })) {
                        // New code, new record: the strikes were the old one's.
                        hosts.limits.health.forget(&id);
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
                        hosts.limits.health.forget(&id);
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
                    let _ = reply.send(runs::page_view(&mut host, &workspace, &slug));
                }
                PluginRequest::BridgeCommand {
                    plugin_id,
                    slug,
                    command,
                    args_json,
                    page,
                    reply,
                } => {
                    let result = runs::run_bridge_command(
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
                        page,
                    );
                    let _ = reply.send(result);
                }
                PluginRequest::HasReadLaterHandler { reply } => {
                    let _ = reply.send(host.has_read_later_handler());
                }
                PluginRequest::ReadLater { event, reply } => {
                    let result =
                        runs::run_read_later(&mut host, &workspace, &storage_root, &hlc, &event);
                    let _ = reply.send(result);
                }
                PluginRequest::Wake => {
                    if timers_may_run(&loaded_root, &foreground, &workspace) {
                        background.timers(&mut host, clock());
                    }
                }
            }
            Flow::Next
        }));
        match step {
            Ok(Flow::Next) => {}
            Ok(Flow::Stop) => break,
            Err(payload) => {
                tracing::error!(
                    "plugin thread: a request panicked: {}",
                    panic_text(&*payload)
                );
            }
        }
    }
}

/// Whether the loop goes on after one pass.
enum Flow {
    Next,
    Stop,
}

/// The text of a panic payload.
fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic".to_string())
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

/// The marketplace rows, with the plugins this device paused marked: they stay
/// listed so the user finds the Resume button.
fn registry_list<R: StorageRootProvider>(
    storage_root: &R,
    health: &HealthStore,
) -> Result<Vec<MarketplaceItem>, String> {
    let mut items =
        outl_plugins::marketplace_list(&root(storage_root)?).map_err(|e| e.to_string())?;
    for item in &mut items {
        item.paused = health
            .is_paused(&item.id)
            .map(|p| health.paused_line(&item.id, &p));
    }
    Ok(items)
}

/// Hand the notices the startup scan left to the client as a run that only
/// carries errors, once.
fn tell_about_the_last_crash(health: &HealthStore, notifier: &PluginRunNotifier) {
    let errors = health.take_notices();
    if errors.is_empty() {
        return;
    }
    for line in &errors {
        warn!("{line}");
    }
    notifier(&PluginRunDto {
        applied: 0,
        notifications: Vec::new(),
        errors,
        views: Vec::new(),
        projection_errors: Vec::new(),
        undo: None,
    });
}

fn install_official<R: StorageRootProvider>(
    storage_root: &R,
    hlc: &HlcGenerator,
    id: &str,
) -> Result<String, String> {
    outl_plugins::marketplace_install(&root(storage_root)?, &hlc.actor(), id)
        .map_err(|e| e.to_string())
}

fn update<R: StorageRootProvider>(
    storage_root: &R,
    hlc: &HlcGenerator,
    id: &str,
    approved: &[Permission],
) -> Result<UpdateOutcome, String> {
    outl_plugins::marketplace_update(&root(storage_root)?, &hlc.actor(), id, approved)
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
    hosts: &HostFactory,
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
    // The workspace is only asked for twice, each time under a short lock:
    // first whether there is one to load against (so a still-opening
    // workspace costs no plugin loads), then to mark the log synced. Reading
    // manifests and bundles and evaluating each plugin's top level happen
    // with no lock held.
    if !workspace_is_at(workspace, &root) {
        return false; // opener still running — retry on the next request
    }

    // A (re)load means a brand-new host: after a swap the old one carries
    // the previous workspace's plugins + `last_seen` cursor.
    let mut fresh = hosts.build();
    let report = load_installed(&mut fresh, &plugins_dir(&root));
    for (id, err) in &report.failed {
        warn!("plugin {id} failed to load: {err}");
    }
    for (_, line) in &report.paused {
        warn!("{line}");
    }
    if !report.loaded.is_empty() {
        tracing::info!("loaded {} plugin(s)", report.loaded.len());
    }

    // Mark synced against the live log so pre-existing ops don't fire
    // `onOp` hooks at boot — only ops produced *after* this point should.
    // Asked again: the workspace may have been swapped while plugins loaded,
    // and a host marked against another workspace's log would be wrong.
    {
        let guard = workspace.lock();
        let Some(ws) = guard.as_ref() else {
            return false;
        };
        if ws.root.as_deref().is_some_and(|r| r != root) {
            return false;
        }
        fresh.mark_synced(ws);
    }

    // Start the timer clock at load: the first tick is one interval away,
    // never back to back with the bootstrap.
    fresh.due_timers(clock());

    read_later.set(fresh.has_read_later_handler());
    *host = fresh;
    *loaded_root = Some(root);
    true
}

/// Whether a workspace is open and, if it records a root, it is `root`.
fn workspace_is_at(workspace: &Mutex<Option<Workspace>>, root: &std::path::Path) -> bool {
    workspace
        .lock()
        .as_ref()
        .is_some_and(|ws| ws.root.as_deref().is_none_or(|r| r == root))
}
