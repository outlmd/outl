//! Plugin command surface — thin shims over the shared
//! [`PluginService`] (the Boa `Context` lives on a dedicated thread,
//! `!Send`, so these commands only talk to it through the request
//! channel) and the shared reply builders in
//! `outl_tauri_shared::commands::plugin`.
//!
//! Identical to the desktop's surface minus `plugin_keybindings`
//! (chords aren't a mobile surface, so the command is simply not
//! registered).

use tauri::State;

use crate::state::AppState;
use outl_plugins::{MarketplaceItem, Permission, PluginUpdate, SettingsField, UpdateOutcome};
use outl_tauri_shared::commands::plugin::{
    self as shared, PluginPageCommandReply, PluginRunReply, PluginSyncHooksReply,
};
use outl_tauri_shared::plugin_dto::{
    PluginCommandDto, PluginPageViewDto, ToolbarButtonDto, TransformResultDto, TransformerDto,
};
use outl_tauri_shared::{PluginService, PluginUpdateWatcher};

/// List every command contributed by a loaded plugin whose
/// `slash-command` capability the mobile client honors. Empty until the
/// workspace opens and plugins load (best-effort).
#[tauri::command]
pub(crate) async fn plugin_list(
    plugins: State<'_, PluginService>,
) -> Result<Vec<PluginCommandDto>, String> {
    let plugins = plugins.inner().clone();
    Ok(
        tauri::async_runtime::spawn_blocking(move || plugins.list_commands())
            .await
            .unwrap_or_default(),
    )
}

/// List every toolbar button a loaded plugin contributes for the mobile
/// chrome (`host.toolbar_buttons("mobile")`). The header renders one glyph
/// per entry; tapping it fires `plugin_run(plugin_id, command_id)`. Empty
/// until the workspace opens and plugins load (best-effort).
#[tauri::command]
pub(crate) async fn plugin_toolbar(
    plugins: State<'_, PluginService>,
) -> Result<Vec<ToolbarButtonDto>, String> {
    let plugins = plugins.inner().clone();
    Ok(
        tauri::async_runtime::spawn_blocking(move || plugins.list_toolbar())
            .await
            .unwrap_or_default(),
    )
}

/// Tell the plugin thread whether the app is in the foreground. Mobile OSes
/// give a backgrounded app no ticks, so timers wait for the next `true`, which
/// runs the due ones once. The webview calls it from `visibilitychange`.
#[tauri::command]
pub(crate) fn plugin_set_foreground(active: bool, plugins: State<'_, PluginService>) {
    plugins.set_foreground(active);
}

/// List every content transformer granted on the mobile client
/// (`host.transformers()`). The frontend loads this once when the workspace
/// opens and keys on `lang`: a code fence whose language matches fires
/// `plugin_transform(plugin_id, lang, body)`. Empty until the workspace
/// opens and plugins load (best-effort).
#[tauri::command]
pub(crate) async fn plugin_transformers(
    plugins: State<'_, PluginService>,
) -> Result<Vec<TransformerDto>, String> {
    let plugins = plugins.inner().clone();
    Ok(
        tauri::async_runtime::spawn_blocking(move || plugins.list_transformers())
            .await
            .unwrap_or_default(),
    )
}

/// Run a plugin's content transformer for `lang` against `input`, returning
/// the descriptor (`{kind, content}`) it produced — `None` when the
/// transformer declined. Pure render: no workspace mutation, no
/// re-projection, so (unlike `plugin_run`) it carries no refreshed page view.
#[tauri::command]
pub(crate) async fn plugin_transform(
    plugin_id: String,
    lang: String,
    input: String,
    plugins: State<'_, PluginService>,
) -> Result<Option<TransformResultDto>, String> {
    let plugins = plugins.inner().clone();
    tauri::async_runtime::spawn_blocking(move || plugins.transform_block(plugin_id, lang, input))
        .await
        .map_err(|e| format!("plugin task join: {e}"))?
}

/// Run a plugin command. `page_id` is the page currently on screen; the
/// reply carries its refreshed page view so the frontend re-renders
/// without a second round-trip.
#[tauri::command]
pub(crate) async fn plugin_run(
    plugin_id: String,
    command_id: String,
    page_id: Option<String>,
    plugins: State<'_, PluginService>,
    state: State<'_, AppState>,
) -> Result<PluginRunReply, String> {
    shared::run(
        state.inner(),
        plugins.inner(),
        plugin_id,
        command_id,
        page_id,
    )
    .await
}

/// The page `slug` as a plugin draws it, or `None` to keep the outline
/// (no plugin declared a view for the page's `type::`, or the plugin
/// declined or failed). The frontend asks when it opens a page; it is
/// never an error, because a page must open whatever the plugin does.
#[tauri::command]
pub(crate) async fn plugin_page_view(
    slug: String,
    plugins: State<'_, PluginService>,
) -> Result<Option<PluginPageViewDto>, String> {
    let plugins = plugins.inner().clone();
    tauri::async_runtime::spawn_blocking(move || shared::page_view(&plugins, slug))
        .await
        .map_err(|e| format!("plugin task join: {e}"))
}

/// Run a command a rich page view asked for over its bridge, then return
/// the run outcome and the re-rendered view. Every check on what the
/// bridge may run lives in `PluginHost::run_bridge_command`; this wrapper
/// adds none and removes none.
#[tauri::command]
pub(crate) async fn plugin_page_command(
    plugin_id: String,
    slug: String,
    command: String,
    args_json: String,
    plugins: State<'_, PluginService>,
    state: State<'_, AppState>,
) -> Result<PluginPageCommandReply, String> {
    shared::page_command(
        state.inner(),
        plugins.inner(),
        plugin_id,
        slug,
        command,
        args_json,
    )
    .await
}

/// Fire the plugins' `onOp` hook sweep after a user mutation — see the
/// shared body for the re-render / views contract (the confetti path).
#[tauri::command]
pub(crate) async fn plugin_sync_hooks(
    page_id: Option<String>,
    plugins: State<'_, PluginService>,
    state: State<'_, AppState>,
) -> Result<PluginSyncHooksReply, String> {
    shared::sync_hooks(state.inner(), plugins.inner(), page_id).await
}

/// Marketplace rows: the official registry (`plugins.outl.app`) crossed with
/// this workspace's lockfile (installed / enabled flags).
#[tauri::command]
pub(crate) async fn plugin_registry_list(
    plugins: State<'_, PluginService>,
) -> Result<Vec<MarketplaceItem>, String> {
    let plugins = plugins.inner().clone();
    tauri::async_runtime::spawn_blocking(move || plugins.registry_list())
        .await
        .map_err(|e| format!("plugin task join: {e}"))?
}

/// Tap-to-install an official plugin by id; returns the installed name.
#[tauri::command]
pub(crate) async fn plugin_install_official(
    id: String,
    plugins: State<'_, PluginService>,
) -> Result<String, String> {
    let plugins = plugins.inner().clone();
    tauri::async_runtime::spawn_blocking(move || plugins.install_official(id))
        .await
        .map_err(|e| format!("plugin task join: {e}"))?
}

/// Installed plugins with a newer version this outl can run, checked now. The
/// answer is also kept by the watcher and emitted as `plugin-updates`.
#[tauri::command]
pub(crate) async fn plugin_updates(
    state: State<'_, AppState>,
    watcher: State<'_, PluginUpdateWatcher>,
) -> Result<Vec<PluginUpdate>, String> {
    shared::updates(state.inner(), watcher.inner()).await
}

/// The workspace opened or changed: check for updates again now, in the
/// background. The answer arrives as `plugin-updates`.
#[tauri::command]
pub(crate) fn plugin_updates_recheck(watcher: State<'_, PluginUpdateWatcher>) {
    watcher.recheck();
}

/// Whether this device updates plugins on its own (`[plugins] auto_update`).
#[tauri::command]
pub(crate) fn plugin_auto_update_get() -> bool {
    shared::auto_update_get()
}

/// Turn automatic plugin updates on or off for this device. Only updates that
/// ask for no new permission are ever applied.
#[tauri::command]
pub(crate) fn plugin_auto_update_set(
    enabled: bool,
    watcher: State<'_, PluginUpdateWatcher>,
) -> Result<(), String> {
    shared::auto_update_set(watcher.inner(), enabled)
}

/// Update an installed official plugin, keeping its config and data. Answers
/// `needs_approval` (nothing changed) when the new version wants permissions
/// outside `approved`.
#[tauri::command]
pub(crate) async fn plugin_update(
    id: String,
    approved: Vec<Permission>,
    plugins: State<'_, PluginService>,
    watcher: State<'_, PluginUpdateWatcher>,
) -> Result<UpdateOutcome, String> {
    let plugins = plugins.inner().clone();
    let watcher = watcher.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        shared::update_plugin(&plugins, &watcher, id, approved)
    })
    .await
    .map_err(|e| format!("plugin task join: {e}"))?
}

/// Enable / disable an installed plugin, then reload.
#[tauri::command]
pub(crate) async fn plugin_set_enabled(
    id: String,
    enabled: bool,
    plugins: State<'_, PluginService>,
) -> Result<(), String> {
    let plugins = plugins.inner().clone();
    tauri::async_runtime::spawn_blocking(move || plugins.set_enabled(id, enabled))
        .await
        .map_err(|e| format!("plugin task join: {e}"))?
}

/// Lift the pause this device put on a plugin that kept being stopped or
/// crashing, and load it again.
#[tauri::command]
pub(crate) async fn plugin_resume(
    id: String,
    plugins: State<'_, PluginService>,
) -> Result<(), String> {
    let plugins = plugins.inner().clone();
    tauri::async_runtime::spawn_blocking(move || plugins.resume(&id))
        .await
        .map_err(|e| format!("plugin task join: {e}"))?
}

/// Uninstall a plugin (delete its dir + lockfile entry), then reload.
#[tauri::command]
pub(crate) async fn plugin_uninstall(
    id: String,
    plugins: State<'_, PluginService>,
) -> Result<bool, String> {
    let plugins = plugins.inner().clone();
    tauri::async_runtime::spawn_blocking(move || plugins.uninstall(id))
        .await
        .map_err(|e| format!("plugin task join: {e}"))?
}

/// Describe a plugin's settings form (config + secret fields).
#[tauri::command]
pub(crate) async fn plugin_settings_describe(
    plugin_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<SettingsField>, String> {
    shared::settings_describe(state.inner(), plugin_id).await
}

/// Set a plaintext config field (coerced to its schema type), then reload.
#[tauri::command]
pub(crate) async fn plugin_config_set(
    plugin_id: String,
    key: String,
    value: String,
    plugins: State<'_, PluginService>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    shared::config_set(state.inner(), plugins.inner(), plugin_id, key, value).await
}

/// Store a secret field in the OS keychain.
#[tauri::command]
pub(crate) async fn plugin_secret_set(
    plugin_id: String,
    key: String,
    value: String,
) -> Result<(), String> {
    shared::secret_set(plugin_id, key, value).await
}

/// Delete a secret field from the keychain.
#[tauri::command]
pub(crate) async fn plugin_secret_remove(plugin_id: String, key: String) -> Result<(), String> {
    shared::secret_remove(plugin_id, key).await
}
