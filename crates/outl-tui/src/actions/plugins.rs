//! JS plugin integration for the TUI.
//!
//! The TUI embeds [`outl_plugins::PluginHost`] like every other client.
//! This module owns the three touch points:
//!
//! - [`App::load_plugins`] — boot: build the host, declare the
//!   capabilities the TUI honors, load every installed plugin off
//!   `<root>/.outl/plugins/`, and mark the host synced so pre-existing
//!   ops don't fire `onOp` hooks on startup.
//! - [`App::run_plugin_command`] — dispatch a plugin-contributed slash
//!   command (selected in the slash menu) through the host, surface its
//!   notifications / errors, and re-project the page if it mutated the
//!   workspace.
//! - [`App::run_plugin_op_hooks`] — the single post-mutation point: run
//!   every plugin's `onOp` hook over the ops applied since the last
//!   sweep, and re-project if a hook mutated the workspace.
//!
//! Plugins are **best-effort**: a host that can't be built, or a plugin
//! that fails to load, never blocks the TUI. The host is `None` only on
//! the rare total-failure path; an empty host (no plugins installed) is
//! still `Some`.

use crate::state::{App, Overlay, PluginSettingsEntry, PluginSettingsState, ToastKind};
use outl_core::id::NodeId;
use outl_md::parse::OutlineNode;
use std::collections::HashMap;

use outl_plugins::settings;
use outl_plugins::{
    load_installed, lockfile_path, plugins_dir, Capability, ClientCapabilities, InstalledPlugins,
    KeyringStore, PluginHost,
};

/// A pending content-transform: `(block id, plugin id, lang, fence body)`.
///
/// Built by [`collect_transform_jobs`] from the parsed AST so the actual
/// `transform_block` call in [`App::recompute_transforms`] borrows
/// nothing from `self.page` (each field is owned).
type TransformJob = (NodeId, String, String, String);

/// Walk the outline AST in DFS preorder — the same order
/// [`App::id_by_flat`] is built in — and collect one [`TransformJob`]
/// per block whose text is a single fenced code block (`` ```<lang> ``
/// … `` ``` ``) whose language a loaded text transformer claims
/// (`langs`: registered-transformer-lang → plugin_id).
///
/// Match precedence: the fence's **raw** language wins (a transformer
/// for a custom language like `mermaid` registers under that exact
/// string), falling back to the canonical form so a transformer
/// registered as `rust` still fires on a `` ```rs `` fence.
///
/// `ids` is the flat NodeId map; a block with no id (sidecar gap) is
/// skipped — without a key there's nowhere to cache the result. The
/// flat cursor advances over every block (collapsed or not) so it stays
/// aligned with `ids`, mirroring the render walk.
fn collect_transform_jobs(
    blocks: &[OutlineNode],
    ids: &[NodeId],
    langs: &HashMap<String, String>,
) -> Vec<TransformJob> {
    let mut jobs = Vec::new();
    let mut cursor = 0usize;
    collect_jobs_rec(blocks, ids, langs, &mut cursor, &mut jobs);
    jobs
}

fn collect_jobs_rec(
    blocks: &[OutlineNode],
    ids: &[NodeId],
    langs: &HashMap<String, String>,
    cursor: &mut usize,
    jobs: &mut Vec<TransformJob>,
) {
    for b in blocks {
        if let Some(id) = ids.get(*cursor).copied() {
            if let Some((lang_raw, body)) = fence_lang_and_body(&b.text) {
                // Prefer an exact match on the fence's raw language
                // (custom langs), then fall back to its canonical alias.
                if let Some((lang, plugin_id)) = resolve_transformer(lang_raw, langs) {
                    jobs.push((id, plugin_id, lang, body));
                }
            }
        }
        *cursor += 1;
        collect_jobs_rec(&b.children, ids, langs, cursor, jobs);
    }
}

/// Resolve a fence's raw language to `(lang to pass to the plugin,
/// plugin_id)` using the registered-transformer map.
///
/// Raw match first so a transformer registered under a custom string
/// (e.g. `mermaid`) wins verbatim; canonical fallback (via
/// [`outl_md::lang::canonical`]) lets a transformer registered as
/// `rust` fire on a `` ```rs `` fence. The returned lang is the one the
/// transformer registered under — the string `transform_block`
/// dispatches on.
fn resolve_transformer(
    lang_raw: &str,
    langs: &HashMap<String, String>,
) -> Option<(String, String)> {
    if let Some(plugin_id) = langs.get(lang_raw) {
        return Some((lang_raw.to_string(), plugin_id.clone()));
    }
    let canon = outl_md::lang::canonical(lang_raw)?;
    let plugin_id = langs.get(canon)?;
    Some((canon.to_string(), plugin_id.clone()))
}

/// If `text` is a single fenced code block and nothing else, return its
/// `(raw lang, body)`. The raw lang is the fence info-string trimmed of
/// surrounding whitespace (`` ```mermaid `` → `mermaid`). The body
/// excludes the opener and closing `` ``` `` and keeps interior
/// newlines verbatim.
///
/// Returns `None` when the text isn't exactly one closed fence (no
/// opener, no closer, or leading/trailing prose) or the info-string is
/// empty — a bare `` ``` `` fence has no language to match a
/// transformer against.
fn fence_lang_and_body(text: &str) -> Option<(&str, String)> {
    let trimmed = text.trim();
    let mut lines = trimmed.lines();
    let first = lines.next()?;
    let lang_raw = first.trim_start().strip_prefix("```")?.trim();
    if lang_raw.is_empty() {
        return None;
    }

    let mut body_lines: Vec<&str> = Vec::new();
    let mut closed = false;
    for line in lines {
        if line.trim_start().starts_with("```") {
            closed = true;
            break;
        }
        body_lines.push(line);
    }
    if !closed {
        return None;
    }
    Some((lang_raw, body_lines.join("\n")))
}

impl App {
    /// Capabilities the TUI implements today: slash commands, op hooks,
    /// keybindings, and **text** content-transformers. A plugin's
    /// `contributes.keybindings` chords are resolved against live
    /// Normal-mode keystrokes in `input/plugin_chord.rs` (single- and
    /// two-chord sequences), so the `keybinding` capability is honored,
    /// not just recognised.
    ///
    /// `ContentTransformerText` is declared but **not**
    /// `ContentTransformerRich`: `rich` output is HTML for a GUI iframe
    /// and has no meaning in a terminal. The host filters rich
    /// transformers out of `transformers()` for us, so the TUI only ever
    /// sees text ones.
    fn client_capabilities() -> ClientCapabilities {
        [
            Capability::SlashCommand,
            Capability::OpHook,
            Capability::Keybinding,
            Capability::ContentTransformerText,
            // A toolbar button is still a runnable command: the slash menu
            // carries it. `ui-render` / `…:rich` are HTML and stay undeclared.
            Capability::ToolbarButton,
            Capability::PageView,
            Capability::CaptureReadLater,
            // Driven from the event loop's tick (`plugin_timers.rs`); no
            // plugin thread in the TUI.
            Capability::Bootstrap,
            Capability::Timer,
        ]
        .into_iter()
        .collect()
    }

    /// Rebuild [`App::transform_cache`] for the current view.
    ///
    /// For each block whose text is a single fenced code block
    /// (`` ```<lang> `` … `` ``` ``), if a loaded plugin claims `<lang>`
    /// as a **text** transformer, run the fence body through
    /// [`outl_plugins::PluginHost::transform_block`] and stash the
    /// resulting text/markdown under the block's `NodeId`. The render
    /// path then substitutes the cached output for the raw fence on
    /// read-only (non-cursor) blocks.
    ///
    /// Pre-compute, not render-time: `transform_block` is `&mut self`
    /// (runs Boa) and outline render only has `&App`. Called from
    /// `load_current_no_autorun` (every reparse) and after plugin / peer
    /// mutations. Best-effort: a plugin error or decline (`Ok(None)`)
    /// leaves the block to render as a raw fence — never crashes.
    ///
    /// Cheap when there's nothing to do: the cache is cleared and we
    /// return immediately if there's no host or no text transformers, so
    /// no fence is even inspected.
    pub(crate) fn recompute_transforms(&mut self) {
        self.transform_cache.clear();

        // Take the host out so we can call `&mut` methods on it without
        // aliasing `self` (we also read `self.page` / `self.id_by_flat`).
        // Put it back unconditionally.
        let Some(mut host) = self.plugin_host.take() else {
            return;
        };

        // One lang → plugin_id map for the text transformers granted on
        // this client. Built once per pass; empty means no work to do.
        let langs: std::collections::HashMap<String, String> = host
            .transformers()
            .into_iter()
            .filter(|t| t.kind == "text")
            .map(|t| (t.lang, t.plugin_id))
            .collect();

        if !langs.is_empty() {
            let jobs = collect_transform_jobs(&self.page.blocks, &self.id_by_flat, &langs);
            for (id, plugin_id, lang, body) in jobs {
                match host.transform_block(&plugin_id, &lang, &body) {
                    Ok(Some(res)) if res.kind == "text" => {
                        self.transform_cache.insert(id, res.content);
                    }
                    // Declined (`Ok(None)`), a `rich` result we can't use,
                    // or an engine error: leave the raw fence to render.
                    Ok(_) => {}
                    Err(e) => {
                        tracing::warn!("content-transformer for `{lang}` failed: {e}");
                    }
                }
            }
        }

        self.plugin_host = Some(host);
    }

    /// Build the plugin host and load every installed plugin.
    ///
    /// Best-effort end to end: on any unexpected error this leaves
    /// `plugin_host = None` and returns — the TUI keeps running. A
    /// per-plugin load failure is recorded in the [`load_installed`]
    /// report and surfaced as a toast, but the other plugins still
    /// load.
    pub(crate) fn load_plugins(&mut self) {
        let mut host = PluginHost::new(Self::client_capabilities());
        host.set_health(self.plugin_health.clone());
        let dir = plugins_dir(&self.workspace_root);
        let report = load_installed(&mut host, &dir);

        // Pre-existing ops in the log must NOT fire `onOp` hooks at
        // startup — only ops the user produces *after* boot should.
        host.mark_synced(&self.workspace);

        self.report_plugin_load(&report);

        self.plugin_host = Some(host);
        self.bootstrap_done = false;
        self.failing_background_commands.clear();
    }

    /// Say what a load did: the plugins that failed, the ones this device
    /// paused (and how to resume them), and the crash the last run left.
    fn report_plugin_load(&mut self, report: &outl_plugins::LoadReport) {
        for (id, err) in &report.failed {
            tracing::warn!("plugin {id} failed to load: {err}");
        }
        if !report.failed.is_empty() {
            self.toast(
                ToastKind::Warning,
                format!("{} plugin(s) failed to load", report.failed.len()),
            );
        }
        if !report.loaded.is_empty() {
            tracing::info!("loaded {} plugin(s)", report.loaded.len());
        }
        for (id, line) in &report.paused {
            let line = self
                .plugin_health
                .is_paused(id)
                .map_or_else(|| line.clone(), |p| p.terminal_message(id));
            tracing::warn!("{line}");
            self.toast(ToastKind::Warning, line);
        }
        for notice in self.plugin_health.take_notices() {
            tracing::warn!("{notice}");
            self.toast(ToastKind::Warning, notice);
        }
    }

    /// Resolve a command **id** (as the slash menu surfaces it) back to
    /// the `(plugin_id, command_id)` pair `run_plugin_command` needs.
    /// Checks contributed commands first, then toolbar buttons (also
    /// runnable on the TUI). `None` when no loaded plugin owns the id.
    pub(crate) fn find_plugin_command(&self, command_id: &str) -> Option<(String, String)> {
        let host = self.plugin_host.as_ref()?;
        host.commands()
            .into_iter()
            .find(|c| c.command_id == command_id)
            .map(|c| (c.plugin_id, c.command_id))
            .or_else(|| {
                host.toolbar_buttons("tui")
                    .into_iter()
                    .find(|t| t.command_id == command_id)
                    .map(|t| (t.plugin_id, t.command_id))
            })
    }

    /// Run a plugin command picked from the slash menu.
    ///
    /// Surfaces the command's `notify` / log output and any errors via
    /// toasts, then re-projects the current page if the command mutated
    /// the workspace (so the new `.md` shows up immediately).
    pub(crate) fn run_plugin_command(&mut self, plugin_id: &str, command_id: &str) {
        self.run_plugin_command_inner(plugin_id, command_id, true);
    }

    /// Shared body of [`App::run_plugin_command`] and the background
    /// runner. `toast_failures: false` keeps `notify` toasts but
    /// swallows failure toasts (the caller dedupes them). Returns
    /// whether the run succeeded (no engine error, no intent errors).
    pub(crate) fn run_plugin_command_inner(
        &mut self,
        plugin_id: &str,
        command_id: &str,
        toast_failures: bool,
    ) -> bool {
        // Take the host out so we can hand `&mut self.workspace` to it
        // without aliasing `self`. Put it back unconditionally.
        let Some(mut host) = self.plugin_host.take() else {
            return false;
        };
        let result = host.run_command(&mut self.workspace, &self.hlc, plugin_id, command_id);
        self.plugin_host = Some(host);

        match result {
            Ok(run) => {
                let mutated = run.applied > 0;
                let errors: &[String] = if toast_failures { &run.errors } else { &[] };
                self.surface_plugin_run(&run.notifications, errors);
                if mutated {
                    self.reproject_after_plugin(Some(&run.touched_pages));
                }
                run.errors.is_empty()
            }
            Err(e) => {
                if toast_failures {
                    self.toast(ToastKind::Error, format!("plugin command failed: {e}"));
                } else {
                    tracing::warn!("background plugin command {plugin_id}/{command_id}: {e}");
                }
                false
            }
        }
    }

    /// The single post-mutation hook: dispatch every op applied since
    /// the last sweep to plugins' `onOp` handlers. Re-projects the page
    /// if a hook mutated the workspace.
    ///
    /// Cheap and idempotent when nothing changed (the host short-circuits
    /// on `last_seen == log.len()`), so the event loop can call it after
    /// every keystroke that might have touched the workspace.
    pub(crate) fn run_plugin_op_hooks(&mut self) {
        if self.plugin_host.is_none() {
            return;
        }
        // Never run hooks mid-Insert: a hook that mutates the workspace
        // would trigger `reproject_after_plugin` → `load_current`, which
        // reparses from disk and would clobber the in-flight Insert
        // buffer. Insert-mode text isn't in the op log until the commit
        // boundary anyway, so there's nothing new to dispatch yet. The
        // hook fires on the next Normal-mode tick after `commit_insert`
        // appends the edit op. (Same policy as the peer-ops poller's
        // `pending_reload` deferral.)
        if matches!(self.mode, crate::state::Mode::Insert { .. }) {
            return;
        }
        let Some(mut host) = self.plugin_host.take() else {
            return;
        };
        let result = host.sync_hooks(&mut self.workspace, &self.hlc);
        self.plugin_host = Some(host);

        match result {
            Ok(run) => {
                let mutated = run.applied > 0;
                self.surface_plugin_run(&run.notifications, &run.errors);
                if mutated {
                    self.reproject_after_plugin(Some(&run.touched_pages));
                }
            }
            Err(e) => {
                self.toast(
                    ToastKind::Error,
                    format!("plugin op-hook sweep failed: {e}"),
                );
            }
        }
    }

    /// Show a plugin's `notify` messages and errors as toasts.
    fn surface_plugin_run(&mut self, notifications: &[String], errors: &[String]) {
        for note in notifications {
            self.toast(ToastKind::Info, note.clone());
        }
        for err in errors {
            self.toast(ToastKind::Error, format!("plugin: {err}"));
        }
    }

    /// Re-project `.md` after a plugin mutated the in-memory workspace.
    ///
    /// A plugin's intents land in the op log via `outl-actions` →
    /// `Workspace::apply`, but **don't** touch the `.md` projection on
    /// their own (the action layer never writes files outside
    /// `write_md_atomic`). A plugin can mutate any page — `archive-done`
    /// moves blocks to a *different* page — so a run reports its
    /// `touched_pages` (a moved block's source page included) and only those
    /// are rendered. A path that does not know which pages moved (a
    /// read-later capture) passes `None` and renders every page
    /// (`apply_all_pages_md`). Then `load_current` rebuilds the AST, id map,
    /// and collapsed mirror.
    pub(crate) fn reproject_after_plugin(&mut self, touched: Option<&[outl_core::id::NodeId]>) {
        let projection = match touched {
            Some(pages) => {
                outl_actions::apply_pages_md(&self.workspace, &self.workspace_root, pages)
            }
            None => outl_actions::apply_all_pages_md(&self.workspace, &self.workspace_root),
        };
        for failure in projection.failures {
            self.toast(
                ToastKind::Warning,
                format!(
                    "plugin changes were saved, but markdown projection failed for {}: {}",
                    failure.path.display(),
                    failure.error
                ),
            );
        }
        self.refresh_page_list();
        // A plugin can touch any page, so rebuild the backlink index
        // off-thread rather than incrementally patching one slug.
        self.spawn_backlink_index_rebuild();
        self.load_current();
    }
}

/// Plugin settings overlay: browse installed plugins' config + secret fields
/// and edit them inline. Config writes go to the lockfile (host reloaded next
/// command); secrets go to the OS keychain. All of it is off the plugin host —
/// plain lockfile + keychain I/O via `outl_plugins::settings`.
impl App {
    /// Open the plugin-settings overlay. No-op with a status hint when no
    /// installed plugin exposes a config schema.
    pub(crate) fn open_plugin_settings(&mut self) {
        let entries = self.collect_plugin_settings();
        if entries.is_empty() {
            self.status = "No configurable plugins installed".to_string();
            return;
        }
        let rows: Vec<(usize, usize)> = entries
            .iter()
            .enumerate()
            .flat_map(|(ei, e)| (0..e.fields.len()).map(move |fi| (ei, fi)))
            .collect();
        self.overlay = Some(Overlay::PluginSettings(PluginSettingsState {
            entries,
            rows,
            selected: 0,
            editing: None,
            message: None,
        }));
    }

    /// Describe every installed plugin, keeping only those with fields.
    fn collect_plugin_settings(&self) -> Vec<PluginSettingsEntry> {
        let dir = plugins_dir(&self.workspace_root);
        let lock = InstalledPlugins::load(&lockfile_path(&dir)).unwrap_or_default();
        let store = KeyringStore::new();
        let mut out = Vec::new();
        for id in lock.plugins.keys() {
            if let Ok(fields) = settings::describe(&self.workspace_root, id, &store) {
                if !fields.is_empty() {
                    out.push(PluginSettingsEntry {
                        plugin_id: id.clone(),
                        fields,
                    });
                }
            }
        }
        out
    }

    /// Move the field cursor by `delta` (clamped). Ignored while editing.
    pub(crate) fn plugin_settings_move(&mut self, delta: isize) {
        if let Some(Overlay::PluginSettings(ref mut ps)) = self.overlay {
            if ps.editing.is_some() || ps.rows.is_empty() {
                return;
            }
            let last = ps.rows.len() - 1;
            let next = (ps.selected as isize + delta).clamp(0, last as isize);
            ps.selected = next as usize;
        }
    }

    /// Enter on a field: booleans toggle immediately; everything else starts
    /// an inline edit (config seeded with the current value, secrets blank).
    pub(crate) fn plugin_settings_activate(&mut self) {
        let Some(Overlay::PluginSettings(ref ps)) = self.overlay else {
            return;
        };
        let Some(&(ei, fi)) = ps.rows.get(ps.selected) else {
            return;
        };
        let field = &ps.entries[ei].fields[fi];

        if !field.secret && matches!(field.kind, settings::FieldKind::Boolean) {
            let current = field
                .value
                .as_ref()
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            self.plugin_settings_write(ei, fi, if current { "false" } else { "true" });
            return;
        }

        let seed = if field.secret {
            String::new()
        } else {
            field.value.as_ref().map(value_to_input).unwrap_or_default()
        };
        if let Some(Overlay::PluginSettings(ref mut ps)) = self.overlay {
            ps.editing = Some(seed);
            ps.message = None;
        }
    }

    /// Append a char to the edit buffer.
    pub(crate) fn plugin_settings_edit_push(&mut self, c: char) {
        if let Some(Overlay::PluginSettings(ref mut ps)) = self.overlay {
            if let Some(buf) = ps.editing.as_mut() {
                buf.push(c);
            }
        }
    }

    /// Delete the last char of the edit buffer.
    pub(crate) fn plugin_settings_edit_backspace(&mut self) {
        if let Some(Overlay::PluginSettings(ref mut ps)) = self.overlay {
            if let Some(buf) = ps.editing.as_mut() {
                buf.pop();
            }
        }
    }

    /// Cancel the current inline edit without writing.
    pub(crate) fn plugin_settings_cancel_edit(&mut self) {
        if let Some(Overlay::PluginSettings(ref mut ps)) = self.overlay {
            ps.editing = None;
        }
    }

    /// Commit the edit buffer to the selected field, then refresh it.
    pub(crate) fn plugin_settings_commit_edit(&mut self) {
        let Some(Overlay::PluginSettings(ref ps)) = self.overlay else {
            return;
        };
        let Some(buf) = ps.editing.clone() else {
            return;
        };
        let Some(&(ei, fi)) = ps.rows.get(ps.selected) else {
            return;
        };
        self.plugin_settings_write(ei, fi, &buf);
        if let Some(Overlay::PluginSettings(ref mut ps)) = self.overlay {
            ps.editing = None;
        }
    }

    /// Write `raw` to field `(ei, fi)` — config coerced to its type into the
    /// lockfile, secret into the keychain — and re-describe that plugin so the
    /// overlay reflects the new state. Errors land in the overlay message line.
    fn plugin_settings_write(&mut self, ei: usize, fi: usize, raw: &str) {
        let Some(Overlay::PluginSettings(ref ps)) = self.overlay else {
            return;
        };
        let Some(entry) = ps.entries.get(ei) else {
            return;
        };
        let Some(field) = entry.fields.get(fi) else {
            return;
        };
        let plugin_id = entry.plugin_id.clone();
        let key = field.key.clone();
        let store = KeyringStore::new();

        let result = if field.secret {
            if raw.is_empty() {
                Err("empty value — nothing stored".to_string())
            } else {
                settings::set_secret(&plugin_id, &key, raw, &store).map_err(|e| e.to_string())
            }
        } else {
            settings::coerce(field.kind, raw)
                .map_err(|e| e.to_string())
                .and_then(|v| {
                    settings::set_config(&self.workspace_root, &plugin_id, &key, v)
                        .map_err(|e| e.to_string())
                })
        };

        // Re-describe the plugin so `value` / `isSet` reflect the write.
        let refreshed = settings::describe(&self.workspace_root, &plugin_id, &store).ok();
        if let Some(Overlay::PluginSettings(ref mut ps)) = self.overlay {
            if let (Some(fields), Some(entry)) = (refreshed, ps.entries.get_mut(ei)) {
                entry.fields = fields;
            }
            ps.message = Some(match result {
                Ok(()) => format!("saved {plugin_id}/{key}"),
                Err(e) => e,
            });
        }
    }
}

/// Render a config value as a plain string — the text a user sees and edits
/// (strings unquoted, everything else as JSON). Shared with the overlay view.
pub(crate) fn value_to_input(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

// `outl-plugins` is a hard dependency with its default `js` feature on,
// so the Boa engine is always present in a TUI build — no feature gate.
#[cfg(test)]
#[path = "plugins_tests.rs"]
mod tests;
