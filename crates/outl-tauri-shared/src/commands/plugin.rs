//! Plugin command bodies that combine the [`PluginService`] with a
//! refreshed page view.
//!
//! The pure-delegation commands (`plugin_list`, `plugin_toolbar`, …) are
//! one-line calls into the shared [`PluginService`] and live directly in
//! the client wrappers; only [`run`], [`page_command`] and [`sync_hooks`] have
//! a real body (service call + undo step + optional page re-render), so they
//! live here.
//!
//! Every body here waits on the plugin thread or locks the workspace, so each
//! is `async` and hops onto the blocking pool through [`crate::offload`]: a
//! plugin run takes seconds (it waits on the network) and must never sit on
//! the IPC thread. What the job needs is cloned out of the borrowed
//! [`AppHost`] first, in `ReplyHost`.

use std::path::PathBuf;
use std::sync::Arc;

use outl_actions::BacklinkIndex;
use outl_core::id::NodeId;
use outl_core::workspace::Workspace;
use parking_lot::Mutex;
use serde::Serialize;

use outl_plugins::settings::{self, SettingsField};
use outl_plugins::{KeyringStore, Permission, PluginUpdate, UpdateOutcome};

use crate::helpers::{build_page_view, parse_node_id};
use crate::history_external::record_plugin_step;
use crate::host::{AppHost, HistoryMap};
use crate::offload;
use crate::plugin_dto::{PluginPageViewDto, PluginRunDto};
use crate::plugin_service::{PluginService, SyncHooksOutcome};
use crate::plugin_updates::PluginUpdateWatcher;
use crate::state::PageView;

/// Reply for `plugin_run`: the plugin's notifications / errors / applied
/// count, plus the refreshed [`PageView`] of the page that was on screen
/// when the command fired (so the frontend can re-render in one trip).
///
/// `view` is `None` when no page id was supplied (e.g. the palette /
/// sheet fired before a page loaded) or the page no longer resolves — a
/// plugin can move blocks off the current page, but the page node itself
/// stays.
#[derive(Debug, Clone, Serialize)]
pub struct PluginRunReply {
    pub applied: usize,
    pub notifications: Vec<String>,
    pub errors: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view: Option<PageView>,
    /// HTML documents the plugin emitted via `ctx.ui.render` (gated by
    /// the `ui-render` capability). The frontend plays each as an
    /// ephemeral sandboxed iframe overlay — untrusted plugin output.
    pub views: Vec<String>,
}

/// Reply for `plugin_page_command`: what the command did (the same shape
/// `plugin_run` answers, with the page's refreshed [`PageView`]) and the
/// plugin's re-rendered view. `view` is `null` on the wire (never absent)
/// when the plugin no longer renders one for the page, which tells the
/// client to show the outline.
#[derive(Debug, Clone, Serialize)]
pub struct PluginPageCommandReply {
    pub run: PluginRunReply,
    pub view: Option<PluginPageViewDto>,
}

/// Reply for `plugin_sync_hooks`: the refreshed [`PageView`] when an
/// op-hook mutated the page on screen (`None` on the common no-op path),
/// plus any `ui-render` views the hooks emitted. The views path is the
/// confetti trigger: toggling a block DONE fires `onOp`, the plugin
/// emits HTML, and the frontend plays it as a sandboxed iframe overlay —
/// so it is populated even when no page re-render is needed.
#[derive(Debug, Clone, Default, Serialize)]
pub struct PluginSyncHooksReply {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view: Option<PageView>,
    pub views: Vec<String>,
    /// Failures not attributable to the page currently on screen.
    pub errors: Vec<String>,
}

/// What a plugin command's reply needs from the host, cloned out of the
/// borrowed [`AppHost`] **before** the `await` because a blocking job has to
/// be `'static` (see [`crate::offload`]).
struct ReplyHost {
    workspace: Arc<Mutex<Option<Workspace>>>,
    root: Result<PathBuf, String>,
    history: Option<Arc<HistoryMap>>,
    backlinks: Option<Arc<Mutex<Option<BacklinkIndex>>>>,
    plugins: PluginService,
}

impl ReplyHost {
    fn of<S: AppHost>(state: &S, plugins: &PluginService) -> Self {
        Self {
            workspace: state.workspace_arc(),
            root: state.storage_root(),
            history: state.history_arc(),
            backlinks: state.backlink_index(),
            plugins: plugins.clone(),
        }
    }

    /// The page on screen as the thread wants it. An id that does not parse
    /// is dropped here (no undo step) and reported by [`Self::view_of`].
    fn page_of(page_id: Option<&str>) -> Option<NodeId> {
        page_id.and_then(|id| parse_node_id(id).ok())
    }

    /// The backlinks index is stale after a plugin wrote.
    fn drop_backlinks(&self) {
        if let Some(index) = &self.backlinks {
            crate::commit::discard_slot(index);
        }
    }

    /// What `plugin_run` and `plugin_page_command` do with a finished run:
    /// record the undo step, drop the backlink index, and re-render the page
    /// on screen so the frontend does not need a second round trip.
    fn run_reply(
        &self,
        mut run: PluginRunDto,
        page_id: Option<String>,
    ) -> Result<PluginRunReply, String> {
        if run.applied > 0 {
            record_plugin_step(&self.workspace, self.history.as_deref(), run.undo.take());
            // The plugin mutated the workspace (any page), so the backlinks
            // index is stale; the next `page_backlinks` rebuilds.
            self.drop_backlinks();
        }

        // Re-render the on-screen page from the now-mutated + re-projected
        // workspace. Failure to resolve the page is non-fatal: the mutation
        // already landed, the frontend can fall back to its own reload.
        let view = match page_id {
            Some(id) => {
                let (view, errors) = self.view_of(&id, &mut run.projection_errors)?;
                run.errors.extend(
                    errors
                        .map(|e| format!("markdown projection failed after plugin mutation: {e}")),
                );
                view
            }
            None => {
                run.errors
                    .extend(run.projection_errors.drain(..).map(|error| {
                        format!(
                            "markdown projection failed after plugin mutation: {}",
                            error.error
                        )
                    }));
                None
            }
        };

        Ok(PluginRunReply {
            applied: run.applied,
            notifications: run.notifications,
            errors: run.errors,
            view,
            views: run.views,
        })
    }

    /// The refreshed view of `id`, with the projection failure that belongs
    /// to its `.md` on it; every other failure comes back as text for the
    /// caller's `errors`.
    fn view_of(
        &self,
        id: &str,
        failures: &mut Vec<crate::state::ProjectionFailure>,
    ) -> Result<(Option<PageView>, impl Iterator<Item = String>), String> {
        let page = parse_node_id(id)?;
        let root = self.root.clone()?;
        let mut view = offload::locked(&self.workspace, |ws| {
            Ok(build_page_view(ws, &root, page).ok())
        })
        .unwrap_or(None);
        let mut others = Vec::new();
        for error in failures.drain(..) {
            if let Some(current) = view.as_mut().filter(|view| {
                projection_matches_path(&error, &outl_actions::page_md_path(&root, &view.page))
            }) {
                apply_projection_error(current, &error);
            } else {
                others.push(error.error);
            }
        }
        Ok((view, others.into_iter()))
    }
}

/// Run a plugin command. `page_id` is the page currently on screen; the
/// reply carries its refreshed [`PageView`] so the frontend re-renders
/// without a second round-trip. A plugin can mutate any page, but the view we
/// return is the one the user is looking at.
///
/// The plugin runs with no workspace lock held, so the user's edits made
/// meanwhile survive: an intent aimed at a block they changed is skipped and
/// reported in `errors`.
pub async fn run<S: AppHost>(
    state: &S,
    plugins: &PluginService,
    plugin_id: String,
    command_id: String,
    page_id: Option<String>,
) -> Result<PluginRunReply, String> {
    let host = ReplyHost::of(state, plugins);
    offload::run("plugin_run", move || {
        let page = ReplyHost::page_of(page_id.as_deref());
        let run = host
            .plugins
            .run_command_on_page(plugin_id, command_id, page)?;
        host.run_reply(run, page_id)
    })
    .await
}

/// A plugin's page view, or `None` to show the outline. Never an error: a
/// page opens whatever the plugin does. Blocks on the plugin thread, so
/// call it from the blocking pool and with no workspace lock held.
pub fn page_view(plugins: &PluginService, slug: String) -> Option<PluginPageViewDto> {
    plugins.page_view(slug)
}

/// Run a command a rich page view asked for over the bridge.
///
/// The checks on `plugin_id`, `command` and `args_json` are
/// `PluginHost::check_bridge_command`'s and nothing here repeats them, so
/// this body cannot widen what the bridge accepts. The `run` half is built
/// exactly like `plugin_run`'s, against the page the slug names.
pub async fn page_command<S: AppHost>(
    state: &S,
    plugins: &PluginService,
    plugin_id: String,
    slug: String,
    command: String,
    args_json: String,
) -> Result<PluginPageCommandReply, String> {
    let host = ReplyHost::of(state, plugins);
    offload::run("plugin_page_command", move || {
        let page_id = offload::locked(&host.workspace, |ws| {
            Ok(outl_actions::page::find_by_slug(ws, &slug).map(|id| id.to_string()))
        })
        .unwrap_or(None);
        let page = ReplyHost::page_of(page_id.as_deref());
        let outcome = host
            .plugins
            .bridge_command_on_page(plugin_id, slug, command, args_json, page)?;
        let run = host.run_reply(outcome.run, page_id)?;
        Ok(PluginPageCommandReply {
            run,
            view: outcome.view,
        })
    })
    .await
}

/// Describe a plugin's settings form: every config/secret field with its type,
/// current value, and (for secrets) whether it is set. Read-only: reads the
/// schema + lockfile + keychain directly, so it needs no plugin thread. The
/// keychain read can stall, so it runs on the blocking pool.
pub async fn settings_describe<S: AppHost>(
    state: &S,
    plugin_id: String,
) -> Result<Vec<SettingsField>, String> {
    let root = state.storage_root()?;
    offload::run("plugin_settings_describe", move || {
        settings::describe(&root, &plugin_id, &KeyringStore::new()).map_err(|e| e.to_string())
    })
    .await
}

/// The installed plugins with a newer version this outl can run, checked now.
/// Reads the lockfile and the registry directly, so a slow network never holds
/// up the plugin thread. With no plugin installed it asks nothing of the
/// network. The list is also kept by the watcher and emitted as
/// `plugin-updates`, so every open view hears the same answer.
pub async fn updates<S: AppHost>(
    state: &S,
    watcher: &PluginUpdateWatcher,
) -> Result<Vec<PluginUpdate>, String> {
    let root = state.storage_root()?;
    let watcher = watcher.clone();
    offload::run("plugin_updates", move || {
        let list = outl_plugins::available_updates(&root).map_err(|e| e.to_string())?;
        watcher.record(list.clone());
        Ok(list)
    })
    .await
}

/// Update one plugin after the user's click. On `Updated` the watcher drops it
/// from the list it keeps and tells the app. Blocking (it waits on the plugin
/// thread): call it from the blocking pool.
pub fn update_plugin(
    plugins: &PluginService,
    watcher: &PluginUpdateWatcher,
    id: String,
    approved: Vec<Permission>,
) -> Result<UpdateOutcome, String> {
    let outcome = plugins.update(id.clone(), approved)?;
    if matches!(outcome, UpdateOutcome::Updated { .. }) {
        watcher.forget(&id);
    }
    Ok(outcome)
}

/// Whether this device applies plugin updates on its own (`[plugins]
/// auto_update`, off unless the user turned it on).
pub fn auto_update_get() -> bool {
    outl_config::load().plugins.auto_update
}

/// Save `[plugins] auto_update`. Turning it on checks again now, so an update
/// that was waiting for the switch is applied without waiting for tomorrow.
/// Reads the file first and writes back this one field.
pub fn auto_update_set(watcher: &PluginUpdateWatcher, enabled: bool) -> Result<(), String> {
    if outl_config::managed() {
        return Err("config.toml is managed externally; set [plugins] auto_update there".into());
    }
    let mut cfg = outl_config::load();
    cfg.plugins.auto_update = enabled;
    outl_config::save(&cfg).map_err(|e| e.to_string())?;
    if enabled {
        watcher.recheck();
    }
    Ok(())
}

/// Set a plaintext config field (coerced to its schema type), then reload the
/// host so the running plugin sees the new value. Rejects secret fields —
/// those go through [`secret_set`]. The reload waits on the plugin thread, so
/// the whole body runs on the blocking pool.
pub async fn config_set<S: AppHost>(
    state: &S,
    plugins: &PluginService,
    plugin_id: String,
    key: String,
    value: String,
) -> Result<(), String> {
    let root = state.storage_root()?;
    let plugins = plugins.clone();
    offload::run("plugin_config_set", move || {
        let fields = settings::describe(&root, &plugin_id, &KeyringStore::new())
            .map_err(|e| e.to_string())?;
        let field = fields
            .iter()
            .find(|f| f.key == key)
            .ok_or_else(|| format!("`{plugin_id}` has no config field `{key}`"))?;
        if field.secret {
            return Err(format!("`{key}` is a secret — use secret_set"));
        }
        let coerced = settings::coerce(field.kind, &value).map_err(|e| e.to_string())?;
        settings::set_config(&root, &plugin_id, &key, coerced).map_err(|e| e.to_string())?;
        plugins.reload()
    })
    .await
}

/// Store a secret field's value in the OS keychain. No host reload needed —
/// `ctx.secrets` reads the keychain lazily each turn. The keychain can prompt
/// or stall, so it runs on the blocking pool.
pub async fn secret_set(plugin_id: String, key: String, value: String) -> Result<(), String> {
    if value.is_empty() {
        return Err("empty value — nothing stored".to_string());
    }
    offload::run("plugin_secret_set", move || {
        settings::set_secret(&plugin_id, &key, &value, &KeyringStore::new())
            .map_err(|e| e.to_string())
    })
    .await
}

/// Delete a secret field's value from the keychain (idempotent).
pub async fn secret_remove(plugin_id: String, key: String) -> Result<(), String> {
    offload::run("plugin_secret_remove", move || {
        settings::delete_secret(&plugin_id, &key, &KeyringStore::new()).map_err(|e| e.to_string())
    })
    .await
}

/// Fire the plugins' `onOp` hook sweep after a user mutation.
/// Best-effort op-hooks (root invariant 7's "any state that converges
/// goes through the op log" applies to the *plugin's* writes too — they
/// route through `outl-actions`).
///
/// The frontend calls this once after committing a block mutation. It
/// must be called with **no** workspace lock held by the webview side;
/// the plugin thread takes the lock only to snapshot and to apply, so the
/// hooks never block typing. Views ride back even on the no-op-mutation path
/// (a `ui-render` plugin can emit HTML from its `onOp` hook without mutating
/// the workspace); only the page re-render is gated on `applied > 0`.
pub async fn sync_hooks<S: AppHost>(
    state: &S,
    plugins: &PluginService,
    page_id: Option<String>,
) -> Result<PluginSyncHooksReply, String> {
    let host = ReplyHost::of(state, plugins);
    offload::run("plugin_sync_hooks", move || {
        let page = ReplyHost::page_of(page_id.as_deref());
        let outcome = host.plugins.sync_hooks_on_page(page);
        host.sync_hooks_reply(outcome, page_id)
    })
    .await
}

impl ReplyHost {
    fn sync_hooks_reply(
        &self,
        mut outcome: SyncHooksOutcome,
        page_id: Option<String>,
    ) -> Result<PluginSyncHooksReply, String> {
        let mut errors = Vec::new();
        let view = if outcome.applied > 0 {
            record_plugin_step(
                &self.workspace,
                self.history.as_deref(),
                outcome.undo.take(),
            );
            // A plugin mutated the workspace (any page), so the backlinks
            // index is stale; the next `page_backlinks` rebuilds.
            self.drop_backlinks();
            match page_id {
                Some(id) => {
                    let (view, others) = self.view_of(&id, &mut outcome.projection_errors)?;
                    errors.extend(others.map(|e| {
                        format!("markdown projection failed after plugin hook mutation: {e}")
                    }));
                    view
                }
                None => {
                    errors.extend(outcome.projection_errors.drain(..).map(|error| {
                        format!(
                            "markdown projection failed after plugin hook mutation: {}",
                            error.error
                        )
                    }));
                    None
                }
            }
        } else {
            None
        };
        Ok(PluginSyncHooksReply {
            view,
            views: outcome.views,
            errors,
        })
    }
}

fn projection_matches_path(
    failure: &crate::state::ProjectionFailure,
    current_path: &std::path::Path,
) -> bool {
    failure
        .md_ahead_of_log
        .as_ref()
        .is_some_and(|ahead| current_path.to_string_lossy() == ahead.path)
        || failure
            .path
            .as_deref()
            .is_some_and(|path| current_path.to_string_lossy() == path)
}

fn apply_projection_error(view: &mut PageView, failure: &crate::state::ProjectionFailure) {
    if let Some(ahead) = failure.md_ahead_of_log.clone() {
        view.md_ahead_of_log = Some(ahead);
    } else {
        view.projection_error = Some(failure.error.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::projection_matches_path;
    use outl_actions::ActionError;
    use std::path::Path;

    #[test]
    fn ahead_of_log_matches_only_its_page_path() {
        let error = ActionError::PageMarkdownAheadOfLog {
            path: "/workspace/pages/frozen.md".into(),
            lines: 1,
            sample: "\"offline\"".into(),
        };
        let failure = crate::state::ProjectionFailure::from_error_at(None, &error);

        assert!(projection_matches_path(
            &failure,
            Path::new("/workspace/pages/frozen.md")
        ));
        assert!(!projection_matches_path(
            &failure,
            Path::new("/workspace/pages/current.md")
        ));
    }
}
