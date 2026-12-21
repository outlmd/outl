//! Plugin integration shared by the GUI clients.
//!
//! [`outl_plugins::PluginHost`] embeds a Boa `Context`, which is **not
//! `Send`**. Tauri's `AppState` must be `Send + Sync`, so the host can
//! never live in `AppState` directly. Instead it lives on a **dedicated
//! plugin thread** (`plugin_thread.rs`) that owns it for the
//! process lifetime; [`PluginService`] (which *is* `Send + Sync`) holds
//! only the [`std::sync::mpsc::Sender`] end of a request channel and goes
//! into `AppState`.
//!
//! The `Workspace` itself **is** `Send` and is shared through the same
//! `Arc<Mutex<Option<Workspace>>>` every Tauri command already locks. The
//! plugin thread locks it per request, runs the host, re-projects the
//! `.md` of every page when a plugin mutated anything, then replies over
//! the request's reply channel. The Boa `Context` therefore never crosses
//! a thread boundary.
//!
//! ## Per-client parameters
//!
//! [`PluginService::spawn`] takes the client id (`"desktop"` /
//! `"mobile"` — the host filters keybinding / toolbar contributions by
//! it), a capability-set factory (the desktop honors `keybinding`, the
//! mobile doesn't), and a [`StorageRootProvider`]: the desktop's
//! swap-capable `Arc<Mutex<Option<PathBuf>>>` makes the host reload
//! against a new root after a workspace swap; the mobile's fixed
//! `PathBuf` loads exactly once.
//!
//! Best-effort end to end: a host that can't be built, a plugin that
//! fails to load, or a re-projection error never blocks the editor.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use outl_core::hlc::HlcGenerator;
use outl_core::workspace::Workspace;
use outl_plugins::{ClientCapabilities, MarketplaceItem, ReadLaterEvent};
use parking_lot::Mutex;
use tauri::{Emitter, Manager};

use crate::host::{AppHost, StorageRootProvider};
use crate::plugin_dto::{
    PluginCommandDto, PluginKeybindingDto, PluginPageViewDto, PluginRunDto, ToolbarButtonDto,
    TransformResultDto, TransformerDto,
};
use crate::plugin_thread::{run_plugin_thread, ThreadParams};
use crate::read_later::Delivery;

/// Called from the plugin thread after a background run (bootstrap or timer)
/// that applied ops or reported errors. The client uses it to drop caches and
/// tell the webview to re-read. Runs on the plugin thread: keep it short.
pub type PluginRunNotifier = Arc<dyn Fn(&PluginRunDto) + Send + Sync>;

/// The plugin thread's clock. A client passes `Instant::now`; tests pass a
/// fake so a one-minute timer does not take a minute.
pub type PluginClock = Arc<dyn Fn() -> Instant + Send + Sync>;

/// Event a client emits (mobile) when a background plugin run changed the
/// workspace, so the webview re-reads the current view.
pub const PLUGIN_RAN_EVENT: &str = "plugin-ran";

/// The notifier both GUI clients install: when a background run applied ops,
/// drop the backlinks index and emit `event` so the webview re-reads what is
/// on screen. Each client picks the event (desktop reuses
/// `workspace-reconciled`, mobile emits [`PLUGIN_RAN_EVENT`]).
///
/// `S` is managed after the plugin thread spawns, so it is looked up per call:
/// a run cannot happen before the workspace opens, but `try_state` keeps that
/// an invariant of the data rather than of the startup order.
pub fn app_run_notifier<S: AppHost + Send + Sync + 'static>(
    app: tauri::AppHandle,
    event: &'static str,
) -> PluginRunNotifier {
    Arc::new(move |run| {
        if run.applied == 0 {
            return;
        }
        if let Some(state) = app.try_state::<S>() {
            crate::commit::invalidate_backlink_index(&*state);
        }
        if let Err(e) = app.emit(event, ()) {
            tracing::warn!("emit {event}: {e}");
        }
    })
}

/// A request handed to the plugin thread. Each carries a one-shot reply
/// channel the thread sends the result back on; the caller blocks on the
/// matching `Receiver` (`recv()`), so the Tauri command stays synchronous
/// and never holds the workspace `Mutex` across the wait.
pub(crate) enum PluginRequest {
    /// List every command contributed by a loaded plugin.
    ListCommands {
        reply: Sender<Vec<PluginCommandDto>>,
    },
    /// List every `keybinding` a plugin contributed for this client.
    /// Only the desktop registers a command for it; on a client without
    /// the `keybinding` capability the host returns an empty list.
    ListKeybindings {
        reply: Sender<Vec<PluginKeybindingDto>>,
    },
    /// List every `toolbar-button` a plugin contributed for this client.
    ListToolbar {
        reply: Sender<Vec<ToolbarButtonDto>>,
    },
    /// Run a plugin command. Reply is `Err(String)` on a host-level
    /// failure (no such plugin, engine error); `Ok` carries the per-run
    /// notifications / errors even when individual intents were denied.
    RunCommand {
        plugin_id: String,
        command_id: String,
        reply: Sender<Result<PluginRunDto, String>>,
    },
    /// Run every plugin's `onOp` hook over ops applied since the last
    /// sweep. Reply carries the number of intents the hooks applied (so
    /// the caller knows whether to re-render) plus any `ui-render` views
    /// the hooks emitted (the confetti path: a DONE toggle fires `onOp`,
    /// the plugin emits HTML, the client plays it as an overlay).
    /// Best-effort.
    SyncHooks { reply: Sender<SyncHooksOutcome> },
    /// List every content transformer a plugin declared for a code-fence
    /// language (gated by `content-transformer:text` / `:rich` upstream).
    ListTransformers { reply: Sender<Vec<TransformerDto>> },
    /// Run a plugin's content transformer for `lang` against `input` (a
    /// fence body). Reply is `Err(String)` on a host-level failure;
    /// `Ok(None)` when the transformer declined or no plugin owns `lang`.
    /// Read-only — never mutates the workspace, so no re-projection.
    TransformBlock {
        plugin_id: String,
        lang: String,
        input: String,
        reply: Sender<Result<Option<TransformResultDto>, String>>,
    },
    /// Fetch the official registry and cross-reference it with this
    /// workspace's lockfile → the marketplace rows. Network + lockfile
    /// read; runs on the plugin (non-tokio) thread so blocking HTTP is
    /// fine.
    RegistryList {
        reply: Sender<Result<Vec<MarketplaceItem>, String>>,
    },
    /// Download + install an official plugin by id (tap-to-install), then
    /// reload the host so it's live. Reply is the installed name.
    InstallOfficial {
        id: String,
        reply: Sender<Result<String, String>>,
    },
    /// Flip a plugin's `enabled` flag in the lockfile, then reload.
    SetEnabled {
        id: String,
        enabled: bool,
        reply: Sender<Result<(), String>>,
    },
    /// Uninstall a plugin (delete its dir + lockfile entry), then reload.
    Uninstall {
        id: String,
        reply: Sender<Result<bool, String>>,
    },
    /// Force the host to reload from the lockfile before the next request —
    /// used after a config edit so the running plugin picks up the new config.
    Reload { reply: Sender<Result<(), String>> },
    /// Render `slug` through the plugin that declared a view for its
    /// `type::`. `None` is "show the outline": no plugin, no such page, no
    /// matching type, or the plugin declined or failed.
    PageView {
        slug: String,
        reply: Sender<Option<PluginPageViewDto>>,
    },
    /// Run a command a rich page view asked for over the bridge, then
    /// re-render the view. `PluginHost::run_bridge_command` owns every check.
    BridgeCommand {
        plugin_id: String,
        slug: String,
        command: String,
        args_json: String,
        reply: Sender<Result<BridgeCommandOutcome, String>>,
    },
    /// Evaluate due timers now. No reply: it is queued behind whatever the
    /// thread is already running.
    Wake,
    /// Whether a loaded plugin handles read-later captures. Loads the host
    /// first, which is the point: it fills [`ReadLaterCache`].
    HasReadLaterHandler { reply: Sender<bool> },
    /// Hand a prepared read-later capture to the plugins that handle it.
    ReadLater {
        event: ReadLaterEvent,
        reply: Sender<Result<Delivery, String>>,
    },
}

/// What a bridge command produced: the run, and the view after it.
#[derive(Debug, Clone)]
pub struct BridgeCommandOutcome {
    pub run: PluginRunDto,
    pub view: Option<PluginPageViewDto>,
}

/// "Does a loaded plugin handle read-later captures", answered without a
/// round trip. Written by the plugin thread whenever it (re)loads, read by
/// the capture drain, which runs on the IPC thread and so must never wait
/// behind a plugin that is busy running JS.
///
/// Three states rather than a bool, because "not loaded yet" is not "no":
/// answering `false` there would land every link saved before the first
/// plugin request as a bare URL.
#[derive(Clone, Default)]
pub(crate) struct ReadLaterCache(Arc<AtomicU8>);

impl ReadLaterCache {
    const NO: u8 = 1;
    const YES: u8 = 2;

    pub(crate) fn get(&self) -> Option<bool> {
        match self.0.load(Ordering::Acquire) {
            Self::NO => Some(false),
            Self::YES => Some(true),
            _ => None,
        }
    }

    pub(crate) fn set(&self, handles: bool) {
        let v = if handles { Self::YES } else { Self::NO };
        self.0.store(v, Ordering::Release);
    }

    /// Forget the answer: the host is about to be rebuilt, and the next
    /// load writes the new one.
    pub(crate) fn clear(&self) {
        self.0.store(0, Ordering::Release);
    }
}

/// What a `SyncHooks` sweep produced: how many intents the op-hooks
/// applied (drives the re-render decision) and the HTML views they
/// emitted via `ctx.ui.render` (played as sandboxed iframe overlays).
#[derive(Debug, Clone, Default)]
pub struct SyncHooksOutcome {
    pub applied: usize,
    pub views: Vec<String>,
    /// Projection failures after hook intents were durably applied.
    pub(crate) projection_errors: Vec<crate::state::ProjectionFailure>,
}

/// `Send + Sync` handle to the plugin thread. Stored in `AppState`.
///
/// Cloneable: every clone shares the same `mpsc::Sender`, so any Tauri
/// command can reach the single plugin thread.
#[derive(Clone)]
pub struct PluginService {
    tx: Sender<PluginRequest>,
    read_later: ReadLaterCache,
    /// `false` while the app is backgrounded (mobile): the thread runs no
    /// timer then. Desktop never clears it.
    foreground: Arc<AtomicBool>,
}

impl PluginService {
    /// Spawn the plugin thread and return a handle to it.
    ///
    /// The thread loads every installed plugin from
    /// `<root>/.outl/plugins/` on the first request after the workspace
    /// opens, marks the host synced (so pre-existing ops don't fire
    /// `onOp` at boot), then serves requests until the `Sender` is
    /// dropped. When `storage_root` reports a *different* root later (a
    /// desktop workspace swap), the host is rebuilt against the new root.
    ///
    /// `capabilities` is a factory (not a value) so the thread can build
    /// a fresh host on every (re)load without requiring
    /// `ClientCapabilities: Clone`.
    pub fn spawn<R: StorageRootProvider>(
        client: &'static str,
        capabilities: fn() -> ClientCapabilities,
        workspace: Arc<Mutex<Option<Workspace>>>,
        storage_root: R,
        hlc: HlcGenerator,
    ) -> Self {
        Self::spawn_with(
            client,
            capabilities,
            workspace,
            storage_root,
            hlc,
            Arc::new(|_| {}),
            Arc::new(Instant::now),
        )
    }

    /// [`Self::spawn`] with a `notifier` for background runs and a `clock`.
    pub fn spawn_with<R: StorageRootProvider>(
        client: &'static str,
        capabilities: fn() -> ClientCapabilities,
        workspace: Arc<Mutex<Option<Workspace>>>,
        storage_root: R,
        hlc: HlcGenerator,
        notifier: PluginRunNotifier,
        clock: PluginClock,
    ) -> Self {
        let (tx, rx) = mpsc::channel::<PluginRequest>();
        let read_later = ReadLaterCache::default();
        let foreground = Arc::new(AtomicBool::new(true));
        let params = ThreadParams {
            client,
            capabilities,
            workspace,
            storage_root,
            hlc,
            read_later: read_later.clone(),
            notifier,
            clock,
            foreground: foreground.clone(),
        };
        thread::Builder::new()
            .name("outl-plugin-host".into())
            .spawn(move || run_plugin_thread(rx, params))
            .expect("spawn plugin host thread");
        Self {
            tx,
            read_later,
            foreground,
        }
    }

    /// Tell the thread whether the app is in the foreground. While it is not,
    /// no timer runs; on the way back, due timers get one evaluation.
    pub fn set_foreground(&self, active: bool) {
        let was = self.foreground.swap(active, Ordering::AcqRel);
        if active && !was {
            self.wake();
        }
    }

    /// Ask the thread to evaluate due timers now instead of at its next tick.
    pub fn wake(&self) {
        let _ = self.tx.send(PluginRequest::Wake);
    }

    /// List plugin-contributed commands. Returns an empty vec if the
    /// plugin thread is gone or nothing is loaded yet.
    pub fn list_commands(&self) -> Vec<PluginCommandDto> {
        let (reply, rx) = mpsc::channel();
        if self.tx.send(PluginRequest::ListCommands { reply }).is_err() {
            return Vec::new();
        }
        rx.recv().unwrap_or_default()
    }

    /// List plugin-contributed keybindings for this client. Empty if the
    /// plugin thread is gone, nothing is loaded yet, or the client
    /// doesn't declare the `keybinding` capability (mobile).
    pub fn list_keybindings(&self) -> Vec<PluginKeybindingDto> {
        let (reply, rx) = mpsc::channel();
        if self
            .tx
            .send(PluginRequest::ListKeybindings { reply })
            .is_err()
        {
            return Vec::new();
        }
        rx.recv().unwrap_or_default()
    }

    /// List plugin-contributed toolbar buttons for this client. Empty if
    /// the plugin thread is gone or nothing is loaded yet.
    pub fn list_toolbar(&self) -> Vec<ToolbarButtonDto> {
        let (reply, rx) = mpsc::channel();
        if self.tx.send(PluginRequest::ListToolbar { reply }).is_err() {
            return Vec::new();
        }
        rx.recv().unwrap_or_default()
    }

    /// Run a plugin command and wait for its result.
    pub fn run_command(
        &self,
        plugin_id: String,
        command_id: String,
    ) -> Result<PluginRunDto, String> {
        let (reply, rx) = mpsc::channel();
        self.tx
            .send(PluginRequest::RunCommand {
                plugin_id,
                command_id,
                reply,
            })
            .map_err(|_| "plugin host unavailable".to_string())?;
        rx.recv()
            .map_err(|_| "plugin host did not reply".to_string())?
    }

    /// List plugin-contributed content transformers. Empty if the plugin
    /// thread is gone or nothing is loaded yet.
    pub fn list_transformers(&self) -> Vec<TransformerDto> {
        let (reply, rx) = mpsc::channel();
        if self
            .tx
            .send(PluginRequest::ListTransformers { reply })
            .is_err()
        {
            return Vec::new();
        }
        rx.recv().unwrap_or_default()
    }

    /// Run a content transformer for `lang` against a fence `input`.
    ///
    /// `Ok(None)` means the transformer declined or no plugin owns
    /// `lang`; `Ok(Some(_))` carries the `{kind, content}` descriptor.
    /// Read-only: the plugin thread never locks the workspace for
    /// mutation here, so a transform can't race a concurrent edit.
    pub fn transform_block(
        &self,
        plugin_id: String,
        lang: String,
        input: String,
    ) -> Result<Option<TransformResultDto>, String> {
        let (reply, rx) = mpsc::channel();
        self.tx
            .send(PluginRequest::TransformBlock {
                plugin_id,
                lang,
                input,
                reply,
            })
            .map_err(|_| "plugin host unavailable".to_string())?;
        rx.recv()
            .map_err(|_| "plugin host did not reply".to_string())?
    }

    /// Fire the `onOp` hook sweep and return the outcome: how many
    /// intents the hooks applied (so the caller re-renders only when
    /// something changed) plus any `ui-render` views they emitted.
    ///
    /// Blocks until the sweep is done so a follow-up page render sees any
    /// hook mutation, but a dead thread is a silent empty outcome
    /// (plugins must never block editing). The caller must NOT hold the
    /// workspace `Mutex` — the plugin thread locks it to run the hooks.
    pub fn sync_hooks(&self) -> SyncHooksOutcome {
        let (reply, rx) = mpsc::channel();
        if self.tx.send(PluginRequest::SyncHooks { reply }).is_err() {
            return SyncHooksOutcome::default();
        }
        rx.recv().unwrap_or_default()
    }

    /// Marketplace rows: the official registry crossed with the lockfile.
    pub fn registry_list(&self) -> Result<Vec<MarketplaceItem>, String> {
        let (reply, rx) = mpsc::channel();
        self.tx
            .send(PluginRequest::RegistryList { reply })
            .map_err(|_| "plugin host unavailable".to_string())?;
        rx.recv()
            .map_err(|_| "plugin host did not reply".to_string())?
    }

    /// Tap-to-install an official plugin by id; returns its display name.
    pub fn install_official(&self, id: String) -> Result<String, String> {
        let (reply, rx) = mpsc::channel();
        self.tx
            .send(PluginRequest::InstallOfficial { id, reply })
            .map_err(|_| "plugin host unavailable".to_string())?;
        rx.recv()
            .map_err(|_| "plugin host did not reply".to_string())?
    }

    /// Enable / disable an installed plugin.
    pub fn set_enabled(&self, id: String, enabled: bool) -> Result<(), String> {
        let (reply, rx) = mpsc::channel();
        self.tx
            .send(PluginRequest::SetEnabled { id, enabled, reply })
            .map_err(|_| "plugin host unavailable".to_string())?;
        rx.recv()
            .map_err(|_| "plugin host did not reply".to_string())?
    }

    /// Uninstall a plugin; `true` if anything was removed.
    pub fn uninstall(&self, id: String) -> Result<bool, String> {
        let (reply, rx) = mpsc::channel();
        self.tx
            .send(PluginRequest::Uninstall { id, reply })
            .map_err(|_| "plugin host unavailable".to_string())?;
        rx.recv()
            .map_err(|_| "plugin host did not reply".to_string())?
    }

    /// Force a host reload before the next request. Call after editing a
    /// plugin's config so the running host picks up the new values.
    pub fn reload(&self) -> Result<(), String> {
        let (reply, rx) = mpsc::channel();
        self.tx
            .send(PluginRequest::Reload { reply })
            .map_err(|_| "plugin host unavailable".to_string())?;
        rx.recv()
            .map_err(|_| "plugin host did not reply".to_string())?
    }

    /// The page's view, when a plugin declared one for its `type::`.
    ///
    /// `None` means "show the outline", and covers every way that can
    /// happen: nothing loaded, no plugin with `page-view`, a page of another
    /// type, a plugin that declined or threw, a dead plugin thread. Opening
    /// a page never fails because of this. The caller must NOT hold the
    /// workspace `Mutex` — the plugin thread locks it to render.
    pub fn page_view(&self, slug: String) -> Option<PluginPageViewDto> {
        let (reply, rx) = mpsc::channel();
        self.tx.send(PluginRequest::PageView { slug, reply }).ok()?;
        rx.recv().ok().flatten()
    }

    /// Run `command` for a rich page view's bridge message and return the
    /// run plus the re-rendered view. A refusal (a plugin without
    /// `page-view`, an undeclared command, oversized or non-object args)
    /// is an `Err` and nothing ran.
    pub fn bridge_command(
        &self,
        plugin_id: String,
        slug: String,
        command: String,
        args_json: String,
    ) -> Result<BridgeCommandOutcome, String> {
        let (reply, rx) = mpsc::channel();
        self.tx
            .send(PluginRequest::BridgeCommand {
                plugin_id,
                slug,
                command,
                args_json,
                reply,
            })
            .map_err(|_| "plugin host unavailable".to_string())?;
        rx.recv()
            .map_err(|_| "plugin host did not reply".to_string())?
    }

    /// Whether a loaded plugin handles read-later captures, from the
    /// answer the plugin thread cached at its last load; `None` before
    /// the first load. Never blocks, which is the whole reason it exists.
    pub fn read_later_handler_cached(&self) -> Option<bool> {
        self.read_later.get()
    }

    /// [`Self::read_later_handler_cached`], asking the plugin thread when
    /// nothing is cached yet. **Blocks** until the thread has loaded the
    /// host, so never call it from the IPC thread. `false` when the thread
    /// is gone.
    pub fn has_read_later_handler(&self) -> bool {
        if let Some(known) = self.read_later.get() {
            return known;
        }
        let (reply, rx) = mpsc::channel();
        if self
            .tx
            .send(PluginRequest::HasReadLaterHandler { reply })
            .is_err()
        {
            return false;
        }
        rx.recv().unwrap_or(false)
    }

    /// Deliver a prepared read-later capture. `Ok(Handled)`: a plugin took
    /// it and its intents are applied. `Ok(Fallback)`: nobody handled it,
    /// or a hook threw, so the plain line should land. `Err` means nothing
    /// was decided (thread gone, no workspace) and the capture must stay.
    pub fn read_later(&self, event: ReadLaterEvent) -> Result<Delivery, String> {
        let (reply, rx) = mpsc::channel();
        self.tx
            .send(PluginRequest::ReadLater { event, reply })
            .map_err(|_| "plugin host unavailable".to_string())?;
        rx.recv()
            .map_err(|_| "plugin host did not reply".to_string())?
    }
}
