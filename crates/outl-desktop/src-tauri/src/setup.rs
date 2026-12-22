//! The Tauri `setup` hook: local state, workspace opener, plugin host,
//! `AppState` registration and the cold-start / warm deep-link wiring.
//!
//! Lifted out of `lib.rs` unchanged when that file crossed the size ratchet.

use std::path::PathBuf;
use std::sync::Arc;

use outl_core::hlc::HlcGenerator;
use outl_core::workspace::Workspace;
use outl_exec::RuntimeRegistry;
use outl_tauri_shared::{state::CalendarPrefs, workspace_open::WorkspaceGuards};
use parking_lot::Mutex;
use tauri::Manager;
use tauri_plugin_deep_link::DeepLinkExt;

use crate::deep_link::{dispatch_deep_link, payload_for, PendingDeepLink};
use crate::plugin_service::spawn_plugin_service_for_app;
use crate::state::AppState;
#[cfg(windows)]
use crate::webview_boot;
use crate::workspace_open::{load_or_create_actor, spawn_workspace_opener};
use crate::{open_with, quick_capture, settings, window_paint, workspace_open};

pub(crate) fn run(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(windows)]
    webview_boot::open_main_window(app.handle());
    quick_capture::register(app.handle());
    // Local-only state (the per-device `actor` ULID and the
    // `config.toml`) lives at `~/.config/outl/` — the XDG
    // path the TUI also reads, so the two clients share a
    // single source of truth. Tauri's
    // `app.path().app_config_dir()` (which would resolve to
    // `~/Library/Application Support/app.outl.desktop/` on
    // macOS) is deliberately ignored here.
    let app_config_dir = outl_config::config_dir();
    std::fs::create_dir_all(&app_config_dir)?;

    let actor = load_or_create_actor(&app_config_dir)?;
    let hlc = HlcGenerator::new(actor);

    let settings = settings::load(&app_config_dir);
    let last_workspace = settings.last_workspace.clone();

    // The flat desktop `Settings` drops `[sync]` (see `settings.rs`)
    // and doesn't carry `[calendar]`, so read both straight from
    // `outl_config` here, in one load. Default transport (`File`)
    // leaves iroh off and the `notify` watcher handles detection on
    // its own.
    let global_cfg = outl_config::load();
    // Resolve the journal/clock timezone once, before any workspace
    // opens and renders today's journal (#107). No `[calendar]
    // timezone` → OS local, as before.
    outl_actions::clock::init(global_cfg.calendar.timezone.as_deref());
    // `[calendar] week_start` cached for `workspace_stats` (issue #94).
    // `None` keeps the desktop's historical Monday; restart-to-apply,
    // matching the timezone line above and the TUI.
    let calendar = CalendarPrefs::from_config(&global_cfg.calendar);

    // Repaint the native window from the theme on disk, before
    // the webview draws. See `window_paint`.
    window_paint::repaint_windows(app.handle(), &global_cfg.theme);

    let workspace: Arc<Mutex<Option<Workspace>>> = Arc::new(Mutex::new(None));
    let storage_root: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));
    // Cross-process workspace locks, held for as long as a
    // workspace is open. Written only by `open_workspace_at`.
    let workspace_guards: Arc<Mutex<Option<WorkspaceGuards>>> = Arc::new(Mutex::new(None));
    let backup_root = workspace_open::start_backup(&global_cfg.backup);

    let registry = Arc::new(RuntimeRegistry::with_builtins());
    let fs_watcher = Arc::new(Mutex::new(None));
    let iroh_transport: Arc<Mutex<Option<Arc<dyn outl_actions::SyncTransport>>>> =
        Arc::new(Mutex::new(None));
    let iroh_pairing: Arc<Mutex<Option<outl_sync_iroh::IrohSyncTransport>>> =
        Arc::new(Mutex::new(None));
    let (first_paint, workspace_ready) = workspace_open::start_boot_phase();

    if let Some(path) = last_workspace {
        spawn_workspace_opener(
            workspace.clone(),
            storage_root.clone(),
            workspace_guards.clone(),
            backup_root.clone(),
            fs_watcher.clone(),
            iroh_transport.clone(),
            iroh_pairing.clone(),
            path,
            hlc.clone(),
            app.handle().clone(),
            first_paint.clone(),
            workspace_ready.clone(),
        );
    }

    // Plugin host runs on its own thread (Boa `Context` is
    // `!Send`, so it can't live in `AppState`). It shares the same
    // `workspace` / `storage_root` Arcs every command locks, plus
    // the per-device HLC, and loads plugins from
    // `<root>/.outl/plugins/` on its first request once the
    // workspace is open. See `plugin_service.rs`.
    let plugins = spawn_plugin_service_for_app(
        workspace.clone(),
        storage_root.clone(),
        hlc.clone(),
        app.handle().clone(),
    );
    // Keeps the list of plugin updates and applies the ones the user allowed
    // (`[plugins] auto_update`). Checks when a workspace opens (see
    // `plugin_updates_recheck`), then once a day.
    let plugin_updates = outl_tauri_shared::PluginUpdateWatcher::spawn(
        storage_root.clone(),
        plugins.clone(),
        outl_tauri_shared::plugin_updates::app_sink(app.handle().clone()),
    );
    let wake = outl_tauri_shared::read_later::webview_drain_wake(app.handle().clone());
    let read_later =
        outl_tauri_shared::read_later::ReadLaterJobs::for_plugins(plugins.clone()).with_wake(wake);

    let projection_writer =
        workspace_open::spawn_projection_writer(&workspace, &storage_root, app.handle());

    app.manage(AppState {
        workspace,
        storage_root,
        workspace_guards,
        backup_root,
        hlc,
        settings: Arc::new(Mutex::new(settings)),
        app_config_dir,
        registry,
        fs_watcher,
        iroh_transport,
        iroh_pairing,
        history: Arc::new(Mutex::new(std::collections::HashMap::new())),
        backlink_index: Arc::new(Mutex::new(None)),
        disk_index: Default::default(),
        projection_writer,
        first_paint,
        workspace_ready,
        calendar: Mutex::new(calendar),
        pending_link_append: Default::default(),
        read_later: Some(read_later),
    });
    app.manage(plugins);
    app.manage(plugin_updates);
    app.manage(PendingDeepLink(parking_lot::Mutex::new(None)));

    // Cold start on Linux / Windows: the file the user chose
    // "Open With → outl" for is an argument. Buffer it — the
    // frontend drains it in `AppShell`'s `onMount`, the same
    // way it drains a cold-start deep link, because an emit
    // here would land before any listener exists.
    if let Some(pending) = open_with::pending(app.handle()) {
        for path in open_with::file_paths_from_argv(std::env::args()) {
            pending.offer(path);
        }
    }

    // `outl://` deep links (issue #98). On Linux (and Windows in
    // dev) the scheme is registered at runtime; bundled macOS /
    // Windows builds get it from the `CFBundleURLTypes` /
    // registry entry the plugin writes from tauri.conf.json.
    #[cfg(any(target_os = "linux", all(debug_assertions, windows)))]
    {
        if let Err(err) = app.deep_link().register_all() {
            tracing::warn!("deep link: register_all failed: {err}");
        }
    }
    // Warm path: a URL opened while the app already runs. The
    // frontend listener is up, so emit straight to it.
    let dl_handle = app.handle().clone();
    app.deep_link().on_open_url(move |event| {
        for url in event.urls() {
            dispatch_deep_link(&dl_handle, url.as_str());
        }
    });
    // Cold start: an `outl://` URL that *launched* the app. The
    // frontend hasn't mounted its listener yet, so an emit here
    // would be lost (the app would just open today's journal).
    // Buffer the target instead; `take_pending_deep_link` drains
    // it once the AppShell mounts. Only the first URL is kept.
    if let Ok(Some(urls)) = app.deep_link().get_current() {
        if let Some(payload) = urls
            .first()
            .and_then(|u| payload_for(app.handle(), u.as_str()))
        {
            *app.state::<PendingDeepLink>().0.lock() = Some(payload);
        }
    }

    Ok(())
}
