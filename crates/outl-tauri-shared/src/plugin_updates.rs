//! The watcher that keeps plugin updates current and, when the user opted in,
//! applies them.
//!
//! Policy lives here and in `outl-plugins`; the webview only renders the list
//! it is told about (`plugin-updates`) and asks. One thread, one channel, as
//! `plugin_thread` does it: the thread wakes every hour, asks
//! [`UpdateSchedule`] whether a check is due, and runs [`update_cycle`] over
//! what the registry says. A workspace opening sends `Msg::Recheck`, which
//! makes the next round due at once.
//!
//! An applied update goes through [`PluginService::update`], so the plugin
//! thread reloads the plugin and forgets its health: the plugin that runs
//! afterwards is the new one. The watcher thread never touches the lockfile or
//! the plugin directory itself.
//!
//! The thread is built from closures (`Hooks`) so the rounds are tested
//! without a network, a Tauri app or an hour of waiting.

use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use outl_plugins::{update_cycle, CycleReport, PluginUpdate, UpdateOutcome, UpdateSchedule};
use parking_lot::Mutex;
use tauri::Emitter;

use crate::host::StorageRootProvider;
use crate::plugin_service::{PluginNotice, PluginService, PLUGIN_NOTICE_EVENT};

/// Event the app emits with the current `PluginUpdate[]`: after every check,
/// after an auto-update, and after a manual update removes an id.
pub const PLUGIN_UPDATES_EVENT: &str = "plugin-updates";

/// How often the thread wakes to compare the wall clock with the schedule. A
/// laptop that slept through the wait is due on the first wake after it.
const WAKE: Duration = Duration::from_secs(60 * 60);

/// What the watcher tells the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Emit {
    /// The list now waiting for the user.
    Updates(Vec<PluginUpdate>),
    /// An update that was applied on its own.
    Notice(PluginNotice),
}

type Sink = Arc<dyn Fn(Emit) + Send + Sync>;
type Apply = Box<dyn Fn(&PluginUpdate) -> Result<UpdateOutcome, String> + Send>;

/// What a round needs from the outside.
pub(crate) struct Hooks {
    /// A workspace is open.
    pub workspace_open: Box<dyn Fn() -> bool + Send>,
    /// Ask the registry which installed plugins have a newer version.
    pub fetch: Box<dyn Fn() -> Result<Vec<PluginUpdate>, String> + Send>,
    /// The device's `[plugins] auto_update`, read on every round.
    pub auto_update: Box<dyn Fn() -> bool + Send>,
    /// Update one plugin with nothing newly approved.
    pub apply: Apply,
}

enum Msg {
    Recheck,
    Stop,
}

/// The list the app shows, plus what a round needs to not undo a manual
/// update that landed while it was asking the registry.
#[derive(Default)]
struct State {
    list: Vec<PluginUpdate>,
    /// Bumped by every [`PluginUpdateWatcher::forget`].
    generation: u64,
    /// `(generation, id)` of each manual update, so a round that fetched
    /// before one can drop the id from what it publishes.
    forgotten: Vec<(u64, String)>,
}

type Shared = Arc<Mutex<State>>;

struct Inner {
    tx: Sender<Msg>,
    state: Shared,
    sink: Sink,
}

impl Drop for Inner {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Stop);
    }
}

/// Handle to the watcher thread. Clone it freely; the thread stops when the
/// last clone goes.
#[derive(Clone)]
pub struct PluginUpdateWatcher {
    inner: Arc<Inner>,
}

impl PluginUpdateWatcher {
    /// Start the watcher for a client. Tauri-free apart from `sink`, which is
    /// what the app turns into events (see [`app_sink`]).
    pub fn spawn<R: StorageRootProvider + Sync>(
        root: R,
        plugins: PluginService,
        sink: impl Fn(Emit) + Send + Sync + 'static,
    ) -> Self {
        let root = Arc::new(root);
        let fetch_root = Arc::clone(&root);
        let hooks = Hooks {
            workspace_open: Box::new(move || root.current().is_some()),
            fetch: Box::new(move || {
                let root: PathBuf = fetch_root.current().ok_or("no workspace open")?;
                outl_plugins::available_updates(&root).map_err(|e| e.to_string())
            }),
            auto_update: Box::new(|| outl_config::load().plugins.auto_update),
            apply: Box::new(move |u| plugins.update(u.id.clone(), Vec::new())),
        };
        Self::spawn_with(hooks, Arc::new(sink), WAKE)
    }

    pub(crate) fn spawn_with(hooks: Hooks, sink: Sink, wake: Duration) -> Self {
        let (tx, rx) = mpsc::channel();
        let state: Shared = Arc::default();
        let thread_state = Arc::clone(&state);
        let thread_sink = Arc::clone(&sink);
        // The first round is a recheck: the app just started.
        let _ = tx.send(Msg::Recheck);
        let spawned = std::thread::Builder::new()
            .name("outl-plugin-updates".into())
            .spawn(move || {
                let mut schedule = UpdateSchedule::new();
                let mut had_workspace = false;
                loop {
                    match rx.recv_timeout(wake) {
                        Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                        Ok(Msg::Recheck) => {
                            schedule.reset();
                            // Rechecks queued behind this one ask the same thing.
                            if stop_queued(&rx) {
                                break;
                            }
                        }
                        Err(RecvTimeoutError::Timeout) => {}
                    }
                    if !(hooks.workspace_open)() {
                        // The list belongs to the workspace that closed.
                        if std::mem::take(&mut had_workspace) {
                            clear(&thread_state, &thread_sink);
                        }
                        continue;
                    }
                    had_workspace = true;
                    let started = thread_state.lock().generation;
                    let Some(result) = round(&mut schedule, now_ms(), &hooks) else {
                        continue;
                    };
                    publish(&thread_state, &thread_sink, started, result);
                }
            });
        if let Err(e) = spawned {
            tracing::error!("plugin update watcher did not start: {e}");
        }
        Self {
            inner: Arc::new(Inner { tx, state, sink }),
        }
    }

    /// A workspace opened or changed: check again now, in the background.
    pub fn recheck(&self) {
        let _ = self.inner.tx.send(Msg::Recheck);
    }

    /// Store a fresh list (a manual check) and tell the app.
    pub fn record(&self, updates: Vec<PluginUpdate>) {
        self.inner.state.lock().list = updates.clone();
        (self.inner.sink)(Emit::Updates(updates));
    }

    /// A manual update landed: drop that plugin from the list and tell the app.
    pub fn forget(&self, id: &str) {
        let updates = {
            let mut state = self.inner.state.lock();
            state.generation += 1;
            let generation = state.generation;
            state.forgotten.push((generation, id.to_string()));
            state.list.retain(|u| u.id != id);
            state.list.clone()
        };
        (self.inner.sink)(Emit::Updates(updates));
    }
}

/// One wake. `None`: not due, nothing was asked. `Some(Err)`: the check
/// failed (the schedule backs off an hour). `Some(Ok)`: what the cycle did.
fn round(
    schedule: &mut UpdateSchedule,
    now: u64,
    hooks: &Hooks,
) -> Option<Result<CycleReport, String>> {
    if !schedule.due(now) {
        return None;
    }
    let updates = match (hooks.fetch)() {
        Ok(updates) => updates,
        Err(e) => {
            schedule.failed(now);
            return Some(Err(e));
        }
    };
    let report = update_cycle(updates, (hooks.auto_update)(), |u| (hooks.apply)(u));
    // The registry answered, but an update that did not apply is worth trying
    // again in an hour, not tomorrow.
    if report.failed.is_empty() {
        schedule.ok(now);
    } else {
        schedule.failed(now);
    }
    Some(Ok(report))
}

/// Drain queued messages: `true` when one of them asks the thread to stop.
fn stop_queued(rx: &mpsc::Receiver<Msg>) -> bool {
    loop {
        match rx.try_recv() {
            Ok(Msg::Recheck) => {}
            Ok(Msg::Stop) | Err(mpsc::TryRecvError::Disconnected) => return true,
            Err(mpsc::TryRecvError::Empty) => return false,
        }
    }
}

fn clear(state: &Shared, sink: &Sink) {
    let had_any = {
        let mut state = state.lock();
        !std::mem::take(&mut state.list).is_empty()
    };
    if had_any {
        sink(Emit::Updates(Vec::new()));
    }
}

/// Store and emit what a round found. `started` is the generation when the
/// round began: ids a manual update removed since then stay out.
fn publish(state: &Shared, sink: &Sink, started: u64, result: Result<CycleReport, String>) {
    let report = match result {
        Ok(report) => report,
        Err(e) => {
            tracing::warn!("plugin update check failed: {e}");
            return;
        }
    };
    for (id, error) in &report.failed {
        tracing::warn!("plugin auto-update of `{id}` failed: {error}");
    }
    let remaining = {
        let mut state = state.lock();
        let mut remaining = report.remaining;
        let forgotten = &state.forgotten;
        remaining.retain(|u| !forgotten.iter().any(|(g, id)| *g > started && *id == u.id));
        state.list = remaining.clone();
        remaining
    };
    sink(Emit::Updates(remaining));
    for (name, version) in report.updated {
        sink(Emit::Notice(PluginNotice {
            notifications: vec![format!("{name} updated to {version}")],
            errors: Vec::new(),
        }));
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// The sink both GUI clients use: each [`Emit`] becomes its webview event.
pub fn app_sink(app: tauri::AppHandle) -> impl Fn(Emit) + Send + Sync + 'static {
    move |emit| {
        let sent = match emit {
            Emit::Updates(list) => app.emit(PLUGIN_UPDATES_EVENT, list),
            Emit::Notice(notice) => app.emit(PLUGIN_NOTICE_EVENT, notice),
        };
        if let Err(e) = sent {
            tracing::warn!("emit plugin updates event: {e}");
        }
    }
}

#[cfg(test)]
#[path = "plugin_updates_tests.rs"]
mod tests;
