//! outl-mobile — Tauri 2 mobile companion app.
//!
//! Thin glue layer:
//!
//! - **Storage:** `outl_core::JsonlStorage` writes the op log into the
//!   `ops/` directory of a workspace folder **the user picks** — local
//!   by default, optionally inside an iCloud container (see
//!   `workspace_open` and `workspace_picker`). Each device only writes
//!   to its own `ops-<actor>.jsonl`; iroh P2P is the primary sync, and
//!   iCloud (when the chosen folder lives there) syncs the files for
//!   free on top.
//! - **Actions:** delegated wholesale to `outl-actions` so the TUI,
//!   the desktop, and this mobile app all share the same semantics
//!   for edit / indent / outdent / TODO / delete / move / journal /
//!   page / backlinks.
//! - **Tauri commands:** lightweight wrappers split across
//!   `commands::{workspace, page, block, exec}` that parse `String`
//!   ids, call into `outl-actions`, and return the new outline so the
//!   Solid frontend renders in a single round-trip. The split mirrors
//!   `outl-desktop` 1:1 — same module names, same shape — so a
//!   contributor reading either crate immediately knows the other.
//!
//! ## Async startup
//!
//! The Tauri `setup` callback returns immediately so the WebView
//! starts painting right away. Opening the workspace (filesystem
//! reads + op-log replay) runs on a background thread (see
//! `workspace_open::spawn_workspace_opener`); commands that need
//! the workspace return a `workspace_loading` error until it's ready,
//! and the frontend retries on a short interval. As soon as the
//! workspace lands, Tauri emits a `workspace-ready` event the frontend
//! can listen for to refresh proactively.

// Android-only: primes the JVM-backed global iroh's TLS verifier needs, via a
// JNI entry point `MainActivity.onCreate` calls before boot. The DNS reader's
// global (`ndk_context`) is tao's and must NOT be primed here — see
// `android_globals`, which is not `cfg(android)` precisely so it runs in CI.
#[cfg(test)]
mod android_globals;
#[cfg(target_os = "android")]
mod android_jni;
mod backend_log;
mod bg_sync;
#[cfg(test)]
mod capability_parity;
#[cfg(target_os = "android")]
mod capture_jni;
mod commands;
// iOS-only: LAN peer discovery through the system Bonjour daemon. iOS cannot
// join a multicast group without an Apple-granted entitlement, so the
// socket-level mDNS every other platform uses is unavailable here.
#[cfg(target_os = "ios")]
mod ios_bonjour;
mod iroh_sync;
mod plugin_service;
mod state;
mod workspace_open;
mod workspace_picker;

use std::sync::Arc;

use outl_core::hlc::HlcGenerator;
use outl_core::workspace::Workspace;
use outl_exec::RuntimeRegistry;
use parking_lot::Mutex;
use tauri::{Emitter, Manager};
use tauri_plugin_deep_link::DeepLinkExt;
use tracing::info;

use crate::commands::{
    add_block, attach_asset, backlink_row_op, boot_mark, copy_block_embed, copy_block_markdown,
    copy_block_ref, copy_markdown, create_backlink_sibling, create_block, cut_block, date_title,
    delete_block, delete_page, edit_backlink_block, edit_block, get_editor_diagrams,
    get_telemetry_enabled, get_theme, get_theme_config, import_asset_file, indent_block,
    instantiate_template_at, list_all_pages, list_outline, list_templates_cmd, list_themes,
    merge_pages, move_block_after, move_block_down, move_block_up, next_day, open_asset,
    open_existing_page, open_external_file, open_journal_for, open_page_by_slug, open_ref,
    open_today_journal, outdent_block, outl_emoji_search, outl_peer_list, outl_peer_pair_host,
    outl_peer_pair_join, outl_peer_remove, outl_peer_status, outl_sync_now, page_backlinks,
    paste_block_after, paste_markdown_at, paste_plain_at, plugin_config_set,
    plugin_install_official, plugin_list, plugin_registry_list, plugin_run, plugin_secret_remove,
    plugin_secret_set, plugin_set_enabled, plugin_settings_describe, plugin_sync_hooks,
    plugin_toolbar, plugin_transform, plugin_transformers, plugin_uninstall, previous_day,
    read_asset_data_url, redo_page, reload_workspace, rename_page, resolve_page_labels,
    resolve_ref, search_blocks, search_pages, search_persons, set_backlinks_order,
    set_block_collapsed, set_editor_diagrams, set_telemetry_enabled, split_block, today_slug_cmd,
    toggle_pin, toggle_quote, toggle_todo, undo_page, unfold_ancestors, wait_workspace_ready,
    workspace_stats,
};
// Registered on mobile for the first time by the shared command catalog
// (`outl_tauri_shared::wrappers`): the bodies always existed, only the
// wrappers were missing, so the features were absent by omission rather
// than by decision.
use crate::commands::{
    clear_reminder_snooze, deliver_due_reminders, format_remind_rule, known_property_keys,
    list_reminders, mark_block_done, parse_remind_rule, reminder_action_catalog, reminder_settings,
    set_block_property, set_block_remind, set_page_property, set_reminder_settings, snooze_presets,
    snooze_reminder,
};
use crate::commands::{
    device_activity, drain_capture_inbox, export_markdown, graph_snapshot,
    journal_days_with_content, list_action_support, list_insert_commands, list_open_tasks,
    list_shortcut_bindings, list_trash, merged_edits, page_timeline, resolve_embeds,
    resolve_insert_command, resolve_page_embeds, restore_trash_entry, run_auto_run_blocks,
    run_code_block, undo_merged_edit,
};
use crate::plugin_service::spawn_plugin_service;
use crate::state::AppState;
use outl_tauri_shared::workspace_open::WorkspaceGuards;

use crate::workspace_open::{load_or_create_actor, resolve_storage_root, spawn_workspace_opener};

/// A deep link that arrived during cold start, before the frontend
/// mounted its `deep-link://navigate` listener. The frontend drains it
/// once on boot via [`take_pending_deep_link`] (issue #98). Mirrors the
/// desktop buffer; only the cold-start launch URL populates it.
struct PendingDeepLink(Mutex<Option<serde_json::Value>>);

/// Frontend command: take (and clear) the deep link buffered during cold
/// start. Returns `null` when the app launched normally.
#[tauri::command]
fn take_pending_deep_link(pending: tauri::State<'_, PendingDeepLink>) -> Option<serde_json::Value> {
    pending.0.lock().take()
}

/// Parse an `outl://` URL via the shared `outl_actions` parser into the
/// `{kind, …}` payload the frontend maps onto its `open*` commands.
///
/// A malformed URL is logged at `warn` and returns `None` — never a
/// crash, never a stray page (issue #98). The parser is shared with
/// `outl-desktop` so the two clients can't drift on the scheme contract.
fn deep_link_payload(raw: &str) -> Option<serde_json::Value> {
    use outl_actions::DeepLinkTarget;

    match outl_actions::parse_deep_link(raw) {
        Ok(DeepLinkTarget::Today) => Some(serde_json::json!({ "kind": "today" })),
        Ok(DeepLinkTarget::Capture) => Some(serde_json::json!({ "kind": "capture" })),
        Ok(DeepLinkTarget::Daily(date)) => Some(serde_json::json!({
            "kind": "daily",
            "date": date.format("%Y-%m-%d").to_string(),
        })),
        Ok(DeepLinkTarget::Page(slug)) => Some(serde_json::json!({
            "kind": "page",
            "slug": slug,
        })),
        Err(err) => {
            tracing::warn!("deep link ignored ({raw}): {err}");
            None
        }
    }
}

/// Warm path: an `outl://` URL opened while the app is running. Emit the
/// navigate event (the frontend listener is up) and focus the window.
fn dispatch_deep_link(app: &tauri::AppHandle, raw: &str) {
    let Some(payload) = deep_link_payload(raw) else {
        return;
    };
    if let Err(err) = app.emit("deep-link://navigate", payload) {
        tracing::warn!("deep link: failed to emit navigate event: {err}");
    }
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_focus();
    }
}

/// Repeat Rust's `SIG_IGN` for `SIGPIPE` so a library cannot restore the
/// default and kill the process on the next write to a closed pipe.
#[cfg(unix)]
fn ignore_sigpipe() {
    // SAFETY: `signal` is async-signal-safe. `SIG_IGN` is a valid disposition
    // and does not run user code. `SIG_ERR` is the only failure, and leaving
    // the runtime's existing `SIG_IGN` in place is the outcome we already wanted.
    unsafe {
        let _ = libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    }
}

#[cfg(not(unix))]
fn ignore_sigpipe() {}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Same reason as the desktop: a library that restores SIGPIPE's default
    // disposition kills the process on the next write to a closed pipe.
    // `lossy_stderr` is what keeps the write itself from panicking.
    ignore_sigpipe();

    // Crash reporting (RFC 0377) goes up next, before the subscriber and
    // before the crypto provider, because the crashes worth the most are the
    // ones during boot — the Android app that closed on open is what motivated
    // this, and a reporter installed after the failing call reports nothing.
    //
    // `init` returns `None` unless all four conditions hold. A build without
    // `--features sentry` links no SDK, so this is a no-op in every build but
    // the release pipeline's.
    //
    // Named binding, never `let _ =`: the guard flushes pending events when
    // dropped, and `let _ =` would drop it on this line.
    let _telemetry = outl_telemetry::init("mobile", outl_config::telemetry_enabled());

    // Install a `tracing` subscriber before anything that logs, so the iroh P2P transport's
    // `info!`/`warn!`/`debug!` lines reach the device console (on iOS, stderr
    // surfaces in idevicesyslog / Xcode). Without this the transport runs
    // blind. `RUST_LOG` overrides the default.
    //
    // We use `set_global_default` (NOT `.try_init()`) on purpose: `try_init`
    // also installs a `log`→`tracing` bridge (`LogTracer`) that claims the
    // global `log` logger slot, which would collide with `tauri-plugin-log`
    // below (it installs ITS logger in the same slot). Splitting them keeps
    // `tracing` as the backend for our own `tracing::` events (sync/iroh) and
    // leaves the `log` crate's slot free for the plugin, which owns the
    // frontend + file/webview targets. A double-init just returns `Err`, so
    // `.ok()` keeps it a no-op.
    let backend_log_file = backend_log::open();
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                tracing_subscriber::EnvFilter::new("info,outl_sync_iroh=debug,iroh=info")
            }),
        )
        // stderr **and** a file in the sandbox. On iOS stderr reaches
        // nothing a developer can read — see `backend_log`, which is
        // where that was measured and why the sink exists.
        .with_writer(move || backend_log::Tee::for_event(backend_log_file.as_ref()))
        .log_internal_errors(false)
        .finish();
    let _ = tracing::subscriber::set_global_default(subscriber);

    // rustls 0.23 needs a process-wide CryptoProvider installed before any
    // rustls consumer builds a client. iroh pulls rustls with
    // `default-features = false`, which drops the feature-selected default
    // provider for the whole workspace — so reqwest (Tauri's asset protocol,
    // serving the webview) panics in `ClientBuilder::build()` at boot. Install
    // `ring` (the provider in our dep graph) explicitly so every rustls user
    // shares it. Ignore the error: a second call just means it's already set.
    let _ = rustls::crypto::ring::default_provider().install_default();

    // Start LAN peer discovery before the transport binds. Order is not
    // load-bearing (an unregistered advertiser makes `publish` a no-op, and
    // iroh republishes on every address change), but browsing early means the
    // first sync pass already has the LAN answers.
    #[cfg(target_os = "ios")]
    ios_bonjour::install();

    let builder = tauri::Builder::default()
        // Unified logging (React-Native-style): the frontend logs via
        // `@tauri-apps/plugin-log` + `attachConsole()`, and everything lands on
        // three targets — Stdout (idevicesyslog / terminal), the Webview console,
        // and a rotating file in the OS log dir (`~/Library/Logs/<bundle>/` on
        // macOS; the app's log dir on iOS) so a device build is debuggable
        // without a cable. This owns the `log` crate slot (see the tracing note
        // above); our own `tracing::` events still go to stderr via the
        // subscriber.
        .plugin(
            tauri_plugin_log::Builder::new()
                .targets([
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout),
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Webview),
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::LogDir {
                        file_name: None,
                    }),
                ])
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_deep_link::init())
        // OS banners for `remind::` rules. Registering the plugin does
        // not prompt for permission — the frontend asks only when the
        // user turns reminders on.
        .plugin(tauri_plugin_notification::init());

    // Camera/QR scanning is the device-pairing entry point and only
    // compiles on the mobile targets (Android + iOS). Gate it behind
    // `cfg(mobile)` so the desktop/host build of this crate stays clean.
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init());
    // Haptics: same mobile-only gate. `src/lib/haptics.ts` is a no-op off Tauri.
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_haptics::init());

    builder
        .setup(|app| {
            let local_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("app data dir: {e}"))?;
            std::fs::create_dir_all(&local_dir)?;

            let actor = load_or_create_actor(&local_dir)?;
            // Storage is a local folder synced by iroh (no iCloud).
            // `resolve_storage_root` reopens the previously chosen path
            // (`WorkspaceCfg.last`) when present, otherwise defaults to the
            // app-local `<app-data-dir>/outl/`. Change detection is the iroh
            // reload signal — there is no filesystem watcher.
            let global_cfg = outl_config::load();
            let persisted = global_cfg.workspace.last;
            // Resolve the journal/clock timezone before the workspace opener
            // renders today's journal (#107). No `[calendar] timezone` → OS
            // local, as before.
            outl_actions::clock::init(global_cfg.calendar.timezone.as_deref());

            // `[calendar] week_start` cached for `workspace_stats` (issue #94).
            // `None` keeps the phone's historical Sunday.
            let calendar_week_start = global_cfg.calendar.week_start;
            let storage_root = resolve_storage_root(&local_dir, persisted.as_deref());
            std::fs::create_dir_all(&storage_root)?;
            info!("workspace root {}", storage_root.display());
            let hlc = HlcGenerator::new(actor);

            let workspace: Arc<Mutex<Option<Workspace>>> = Arc::new(Mutex::new(None));
            // Cross-process workspace locks, held for as long as the
            // workspace is open. Written only by `open_workspace_at`.
            let workspace_guards: Arc<Mutex<Option<WorkspaceGuards>>> = Arc::new(Mutex::new(None));

            // One backup thread for the process, aimed at the workspace
            // by the opener once the open succeeds.
            let backup_root = outl_actions::backup::BackupRoot::new();
            outl_actions::backup::spawn_auto_pass(
                backup_root.clone(),
                global_cfg.backup.enabled,
                global_cfg.backup.interval_minutes,
            );

            // The interactive phase: the orphan sweep, the snapshot
            // refresh and the signal that lets iroh bind all wait for the
            // frontend's `first_content` mark. The deadline that bounds
            // that wait is armed by the opener, once the jobs exist —
            // armed here it would race the *open* instead of the paint.
            // See `workspace_open::FIRST_PAINT_DEADLINE`.
            let first_paint = outl_tauri_shared::FirstPaintGate::new();
            let workspace_ready = Arc::new(outl_tauri_shared::WorkspaceReady::new());

            // Gate on the opener finishing: see `iroh_sync::wire_iroh_transport`.
            let (open_done_tx, open_done_rx) = std::sync::mpsc::channel();
            spawn_workspace_opener(
                workspace.clone(),
                workspace_guards.clone(),
                backup_root,
                storage_root.clone(),
                hlc.clone(),
                app.handle().clone(),
                open_done_tx,
                first_paint.clone(),
                workspace_ready.clone(),
            );

            let registry = Arc::new(RuntimeRegistry::with_builtins());

            // Wire iroh P2P sync. Driven by the `[sync]` section of the
            // global config: iroh is the default on mobile (P2P is the
            // companion app's whole point), and we only fall back to the
            // iCloud file transport when the config explicitly selects
            // `transport = "file"`. A bind/identity failure logs and
            // returns `None` — the app still runs on the native iCloud
            // watcher, so iroh trouble never blocks startup.
            let iroh = iroh_sync::wire_iroh_transport(
                &app.handle().clone(),
                storage_root.clone(),
                actor,
                open_done_rx,
            );

            // Plugin host runs on its own thread (Boa `Context` is
            // `!Send`, so it can't live in `AppState`). It shares the same
            // `workspace` Arc every command locks, plus an owned clone of
            // the (fixed-for-the-process) storage root and the per-device
            // HLC, and loads plugins from `<root>/.outl/plugins/` on its
            // first request once the workspace is open. See
            // `plugin_service.rs`.
            let plugins =
                spawn_plugin_service(workspace.clone(), storage_root.clone(), hlc.clone());

            // Background projection writer: mutations queue their page
            // here so the `.md` + sidecar write happens off the command
            // thread (async-writes default). `storage_root` is a fixed
            // `PathBuf` here (folder swap is a relaunch), which is itself
            // a `StorageRootProvider`.
            let projection_app = app.handle().clone();
            let projection_writer = outl_tauri_shared::ProjectionWriter::spawn(
                workspace.clone(),
                storage_root.clone(),
                move |failure| {
                    if let Err(error) = projection_app
                        .emit(outl_tauri_shared::PROJECTION_WRITE_FAILED_EVENT, failure)
                    {
                        tracing::warn!("failed to emit projection failure: {error}");
                    }
                },
            );

            app.manage(AppState {
                workspace,
                workspace_guards,
                hlc,
                storage_root,
                registry,
                iroh,
                history: Mutex::new(std::collections::HashMap::new()),
                backlink_index: Arc::new(Mutex::new(None)),
                projection_writer,
                first_paint,
                workspace_ready,
                calendar_week_start,
            });
            app.manage(plugins);
            app.manage(PendingDeepLink(Mutex::new(None)));

            // `outl://` deep links (issue #98). iOS routes the URL to the
            // running app via the registered `CFBundleURLTypes` scheme;
            // no single-instance plugin is needed (iOS is single-instance
            // by construction).
            //
            // Warm path: a URL opened while the app already runs. The
            // frontend listener is up, so emit straight to it.
            let dl_handle = app.handle().clone();
            app.deep_link().on_open_url(move |event| {
                for url in event.urls() {
                    dispatch_deep_link(&dl_handle, url.as_str());
                }
            });
            // Cold start: an `outl://` URL that *launched* the app. The
            // frontend hasn't mounted its listener yet, so buffer the
            // target; `take_pending_deep_link` drains it once `Journal`
            // mounts. Only the first URL is kept.
            if let Ok(Some(urls)) = app.deep_link().get_current() {
                if let Some(payload) = urls.first().and_then(|u| deep_link_payload(u.as_str())) {
                    *app.state::<PendingDeepLink>().0.lock() = Some(payload);
                }
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // Reminders (`remind::`)
            list_reminders,
            reminder_settings,
            set_reminder_settings,
            snooze_reminder,
            snooze_presets,
            clear_reminder_snooze,
            set_block_remind,
            parse_remind_rule,
            format_remind_rule,
            mark_block_done,
            set_block_property,
            // Properties (key catalogue + page-level writer)
            known_property_keys,
            set_page_property,
            deliver_due_reminders,
            reminder_action_catalog,
            // Page / journal navigation
            list_all_pages,
            search_pages,
            search_persons,
            search_blocks,
            list_open_tasks,
            journal_days_with_content,
            outl_emoji_search,
            open_today_journal,
            open_journal_for,
            open_page_by_slug,
            open_existing_page,
            open_ref,
            open_external_file,
            take_pending_deep_link,
            previous_day,
            next_day,
            today_slug_cmd,
            date_title,
            workspace_stats,
            boot_mark,
            wait_workspace_ready,
            resolve_ref,
            // Shortcuts + the per-client support matrix (invariant 12).
            // New on mobile: the help surface can only say *where* an
            // action exists if this device can read the matrix too.
            list_shortcut_bindings,
            list_action_support,
            // Page history out of the op log (read-only). New on mobile.
            page_timeline,
            // Trash: read by `TrashSheet.tsx` (Settings and the palette);
            // `Capability::Trash` records mobile as `Full`.
            list_trash,
            restore_trash_entry,
            graph_snapshot,
            device_activity,
            export_markdown,
            merged_edits,
            drain_capture_inbox,
            undo_merged_edit,
            // Privacy (crash reporting). The phone has no `outl` binary,
            // so this pair is the only opt-out a mobile user has.
            get_telemetry_enabled,
            set_telemetry_enabled,
            // Theme
            list_insert_commands,
            list_themes,
            resolve_insert_command,
            get_theme,
            get_theme_config,
            delete_page,
            rename_page,
            merge_pages,
            page_backlinks,
            set_backlinks_order,
            resolve_page_labels,
            // Structural templates
            list_templates_cmd,
            instantiate_template_at,
            // Mutations
            create_block,
            edit_block,
            edit_backlink_block,
            // Cross-page: the same gestures aimed at a backlink row's
            // own page, where a stale id is refused instead of
            // re-targeted (`commands/backlink_edit.rs`). Registered
            // here because the catalog generates them for every client,
            // and this client's backlink rows call them
            // (`capability_parity.rs` pins that).
            backlink_row_op,
            create_backlink_sibling,
            split_block,
            toggle_todo,
            toggle_quote,
            delete_block,
            indent_block,
            outdent_block,
            move_block_up,
            move_block_down,
            move_block_after,
            set_block_collapsed,
            unfold_ancestors,
            paste_markdown_at,
            paste_block_after,
            paste_plain_at,
            copy_markdown,
            copy_block_markdown,
            cut_block,
            copy_block_ref,
            copy_block_embed,
            // Pages
            toggle_pin,
            // Undo / redo
            undo_page,
            redo_page,
            // Assets (open uploaded file / import a file as a block /
            // read bytes as a data URL for inline render)
            open_asset,
            read_asset_data_url,
            attach_asset,
            import_asset_file,
            reload_workspace,
            // Peer / device management
            outl_peer_list,
            outl_peer_remove,
            outl_peer_status,
            outl_sync_now,
            outl_peer_pair_host,
            outl_peer_pair_join,
            // Plugins (JS host on a dedicated thread — Boa is !Send)
            plugin_list,
            plugin_run,
            plugin_sync_hooks,
            plugin_toolbar,
            plugin_transformers,
            plugin_transform,
            // Marketplace
            plugin_registry_list,
            plugin_install_official,
            plugin_set_enabled,
            plugin_uninstall,
            // Plugin settings (config + secrets)
            plugin_settings_describe,
            plugin_config_set,
            plugin_secret_set,
            plugin_secret_remove,
            // Workspace folder selection (choose where the workspace lives)
            workspace_picker::set_workspace,
            // Code execution. `run_auto_run_blocks` and `resolve_embeds`
            // are new on mobile — they existed in the shared crate all
            // along and were simply never registered here.
            run_code_block,
            run_auto_run_blocks,
            resolve_embeds,
            resolve_page_embeds,
            // Legacy
            list_outline,
            add_block,
            // editor.diagrams (Pele on, or highlighted source)
            get_editor_diagrams,
            set_editor_diagrams,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
