//! Page views and the read-later hook: the two entry points a client calls
//! that are not "run a command" or "an op happened".
//!
//! - A **page view** is a plugin function from a page (slug, title, props and
//!   blocks) to a document a client shows in place of the outline. The page
//!   arrives as the function's argument, but the view is **not** sandboxed to
//!   it: its `ctx` reads the same read model as any turn (every page with its
//!   props, every block with its text, and the templates, see
//!   `build_read_model`). Its scope is "one page as the argument", not "one
//!   page visible".
//! - The **bridge** is how an interactive (rich) view asks the host to run one
//!   of the plugin's own commands. [`PluginHost::run_bridge_command`] is the
//!   single owner of what the bridge accepts, so a client cannot widen it.
//! - The **read-later hook** receives a capture the host fetched and extracted
//!   (`crate::read_later`); the plugin never chooses a URL.
//!
//! Every entry point goes through `prepare_turn` / `finish_turn`, and
//! `finish_turn` runs before the `?`, like the rest of the crate.

use serde_json::Value;

use outl_core::hlc::HlcGenerator;
use outl_core::workspace::Workspace;

use crate::capability::Capability;
use crate::error::{PluginError, Result};
use crate::model::{PageViewResult, ReadLaterEvent};

use super::project::{build_read_model, project_page};
use super::{PluginHost, PluginRun};

/// Largest `args` JSON (bytes) a bridge message may carry.
pub const MAX_BRIDGE_ARGS_BYTES: usize = 16 * 1024;

/// A page type a loaded plugin renders as a view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageViewEntry {
    /// Owning plugin id.
    pub plugin_id: String,
    /// The `type::` value (lowercase) this view handles.
    pub page_type: String,
    /// Commands the plugin declares, which the bridge may run for this view.
    pub commands: Vec<String>,
}

/// What the host did with a read-later capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadLaterVerdict {
    /// A plugin took it; its intents were applied. The capture file can go.
    Handled,
    /// No plugin handled it, or the hook failed: land the plain journal line.
    Fallback,
}

/// A bridge command's outcome: what the command did and the re-rendered view.
#[derive(Debug, Clone)]
pub struct BridgeOutcome {
    /// What the command run produced (intents applied, logs, errors).
    pub run: PluginRun,
    /// The view after the command, or `None` when the plugin no longer
    /// renders one for this page.
    pub view: Option<PageViewResult>,
}

impl PluginHost {
    /// Page types plugins render as views on this client. Only plugins granted
    /// the `page-view` capability are listed.
    pub fn page_views(&self) -> Vec<PageViewEntry> {
        let mut out = Vec::new();
        for p in &self.plugins {
            if !p.has(Capability::PageView) {
                continue;
            }
            let commands: Vec<String> = p
                .manifest
                .contributes
                .commands
                .iter()
                .map(|c| c.id.clone())
                .collect();
            for v in &p.manifest.contributes.page_views {
                out.push(PageViewEntry {
                    plugin_id: p.manifest.id.clone(),
                    page_type: v.page_type.trim().to_lowercase(),
                    commands: commands.clone(),
                });
            }
        }
        out
    }

    /// Render `slug` through the plugin registered for its `type::`.
    ///
    /// `Ok(None)` means "show the normal outline": no such page, the page has
    /// no `type::` this plugin declared, the plugin has no `page-view`
    /// capability here, or its function declined.
    pub fn render_page_view(
        &mut self,
        workspace: &Workspace,
        plugin_id: &str,
        slug: &str,
    ) -> Result<Option<PageViewResult>> {
        let idx = self.index_of(plugin_id)?;
        if !self.plugins[idx].has(Capability::PageView) {
            return Ok(None);
        }
        let Some(mut snap) = project_page(workspace, slug) else {
            return Ok(None);
        };
        // Which form the client will draw, so a view can skip HTML nobody will
        // see. A client that can run a rich transformer has a webview; the
        // TUI and `outl plugin view` do not declare it.
        snap.json["form"] = if self
            .client_caps
            .contains(&Capability::ContentTransformerRich)
        {
            "rich"
        } else {
            "text"
        }
        .into();
        let Some(page_type) = snap.page_type else {
            return Ok(None);
        };
        let declared = self.plugins[idx]
            .manifest
            .contributes
            .page_views
            .iter()
            .any(|v| v.page_type.trim().eq_ignore_ascii_case(&page_type));
        if !declared {
            return Ok(None);
        }
        // Only a page whose `type::` a plugin declared gets here, so the
        // O(blocks) snapshot is paid for a page that renders, never per open.
        let read_model = build_read_model(workspace);
        self.prepare_turn(idx);
        let config = self.plugins[idx].config.clone();
        let produced =
            self.plugins[idx]
                .engine
                .render_page_view(&page_type, &snap.json, &read_model, &config);
        self.finish_turn(idx);
        let Some(json) = produced.map_err(|e| PluginError::Engine(e.to_string()))? else {
            return Ok(None);
        };
        Ok(Some(serde_json::from_str::<PageViewResult>(&json)?))
    }

    /// Run a command a page view asked for over the bridge, then re-render.
    ///
    /// The single owner of the bridge checks: the plugin must hold
    /// `page-view`, `command` must be one the plugin declares in
    /// `contributes.commands`, and `args_json` must be at most
    /// [`MAX_BRIDGE_ARGS_BYTES`] and a JSON object (or empty). A refusal is a
    /// [`PluginError::Refused`], logged by the caller; nothing runs.
    pub fn run_bridge_command(
        &mut self,
        workspace: &mut Workspace,
        hlc: &HlcGenerator,
        plugin_id: &str,
        slug: &str,
        command: &str,
        args_json: &str,
    ) -> Result<BridgeOutcome> {
        let idx = self.index_of(plugin_id)?;
        if !self.plugins[idx].has(Capability::PageView) {
            return Err(PluginError::Refused(format!(
                "{plugin_id} has no page-view capability"
            )));
        }
        if !self.plugins[idx]
            .manifest
            .contributes
            .commands
            .iter()
            .any(|c| c.id == command)
        {
            return Err(PluginError::Refused(format!(
                "{plugin_id} does not declare command `{command}`"
            )));
        }
        if args_json.len() > MAX_BRIDGE_ARGS_BYTES {
            return Err(PluginError::Refused(format!(
                "args are {} bytes, the limit is {MAX_BRIDGE_ARGS_BYTES}",
                args_json.len()
            )));
        }
        let args: Option<Value> = if args_json.trim().is_empty() {
            None
        } else {
            match serde_json::from_str::<Value>(args_json) {
                Ok(v @ Value::Object(_)) => Some(v),
                Ok(Value::Null) => None,
                _ => {
                    return Err(PluginError::Refused("args must be a JSON object".into()));
                }
            }
        };
        let run = self.run_command_with_args(workspace, hlc, plugin_id, command, args.as_ref())?;
        let view = self.render_page_view(workspace, plugin_id, slug)?;
        Ok(BridgeOutcome { run, view })
    }

    /// Whether any loaded plugin holds `capture:read-later` on this client and
    /// registered an `onReadLater` hook. Cheap enough to ask per drain; the
    /// answer is a JS flag, not a scan.
    pub fn has_read_later_handler(&mut self) -> bool {
        (0..self.plugins.len()).any(|i| {
            self.plugins[i].has(Capability::CaptureReadLater)
                && self.plugins[i].engine.has_read_later_handler()
        })
    }

    /// Deliver a prepared capture to every plugin that handles read-later,
    /// applying the intents they emit.
    ///
    /// [`ReadLaterVerdict::Fallback`] when no plugin handled it, **any** hook
    /// threw, or the intents they emitted did not all apply (none emitted,
    /// denied, failed): the capture then lands as the plain line, never lost. A hook that
    /// threw after emitting intents has those intents dropped (the turn failed),
    /// so a retry cannot double-apply them.
    pub fn dispatch_read_later(
        &mut self,
        workspace: &mut Workspace,
        hlc: &HlcGenerator,
        event: &ReadLaterEvent,
    ) -> Result<ReadLaterVerdict> {
        let event_json = serde_json::to_value(event)?;
        let handlers: Vec<usize> = (0..self.plugins.len())
            .filter(|&i| {
                self.plugins[i].has(Capability::CaptureReadLater)
                    && self.plugins[i].engine.has_read_later_handler()
            })
            .collect();
        if handlers.is_empty() {
            return Ok(ReadLaterVerdict::Fallback);
        }
        let mut turns = Vec::new();
        for i in handlers {
            let read_model = build_read_model(workspace);
            self.prepare_turn(i);
            let config = self.plugins[i].config.clone();
            let turn =
                self.plugins[i]
                    .engine
                    .dispatch_read_later(&event_json, &read_model, &config);
            self.finish_turn(i);
            match turn {
                Ok(t) => turns.push((i, t)),
                Err(e) => {
                    tracing::warn!(plugin = %self.plugins[i].manifest.id, "read-later hook failed: {e}");
                    return Ok(ReadLaterVerdict::Fallback);
                }
            }
        }
        let mut run = PluginRun::default();
        for (i, turn) in turns {
            let perms = self.plugins[i].perms.clone();
            let id = self.plugins[i].manifest.id.clone();
            super::apply_intents(workspace, hlc, &perms, &id, &turn.intents, &mut run);
        }
        for e in &run.errors {
            tracing::warn!("read-later: {e}");
        }
        self.last_seen = workspace.log().len();
        // A hook that wrote nothing, or whose writes were denied or failed,
        // did not take the capture: the line lands instead of the link being
        // lost. A partial failure still falls back, since an extra line is
        // recoverable and a missing one is not.
        if run.applied == 0 || !run.errors.is_empty() {
            return Ok(ReadLaterVerdict::Fallback);
        }
        Ok(ReadLaterVerdict::Handled)
    }
}
