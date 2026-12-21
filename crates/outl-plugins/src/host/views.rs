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

use super::{PluginHost, PluginRun, TurnSnapshot};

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
        match self.snapshot_page_view(workspace, plugin_id, slug)? {
            Some(snapshot) => self.run_page_view_turn(snapshot),
            None => Ok(None),
        }
    }

    /// Check what a page view's bridge message may ask for, and parse its
    /// args: the plugin must hold `page-view`, `command` must be one the
    /// plugin declares in `contributes.commands`, and `args_json` must be at
    /// most [`MAX_BRIDGE_ARGS_BYTES`] and a JSON object (or empty). A refusal
    /// is a [`PluginError::Refused`], logged by the caller; nothing runs.
    ///
    /// The single owner of the bridge checks, so a client that drives the
    /// turn in pieces (`run_command_turn`) cannot widen what the bridge
    /// accepts.
    pub fn check_bridge_command(
        &self,
        plugin_id: &str,
        command: &str,
        args_json: &str,
    ) -> Result<Option<Value>> {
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
        if args_json.trim().is_empty() {
            return Ok(None);
        }
        match serde_json::from_str::<Value>(args_json) {
            Ok(v @ Value::Object(_)) => Ok(Some(v)),
            Ok(Value::Null) => Ok(None),
            _ => Err(PluginError::Refused("args must be a JSON object".into())),
        }
    }

    /// Run a command a page view asked for over the bridge, then re-render.
    ///
    /// Checked by [`check_bridge_command`](Self::check_bridge_command).
    pub fn run_bridge_command(
        &mut self,
        workspace: &mut Workspace,
        hlc: &HlcGenerator,
        plugin_id: &str,
        slug: &str,
        command: &str,
        args_json: &str,
    ) -> Result<BridgeOutcome> {
        let args = self.check_bridge_command(plugin_id, command, args_json)?;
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
    /// denied, failed): the capture then lands as the plain line, never lost. A
    /// hook that threw after emitting intents has those intents dropped (the
    /// turn failed), so a retry cannot double-apply them.
    pub fn dispatch_read_later(
        &mut self,
        workspace: &mut Workspace,
        hlc: &HlcGenerator,
        event: &ReadLaterEvent,
    ) -> Result<ReadLaterVerdict> {
        let snapshot = TurnSnapshot::capture(workspace);
        let pending = self.run_read_later_turn(snapshot, event)?;
        Ok(self.apply_read_later(workspace, hlc, pending).0)
    }
}
