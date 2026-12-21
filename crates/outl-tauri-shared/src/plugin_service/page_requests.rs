//! The `*_on_page` variants of the plugin requests: the same call with the page
//! on screen, so the reply carries the renders the undo step is built from.
//! They block until the run is done (seconds), so call them from the blocking
//! pool with no lock held.

use std::sync::mpsc;

use outl_core::id::NodeId;

use super::{BridgeCommandOutcome, PluginRequest, PluginService, SyncHooksOutcome};
use crate::plugin_dto::PluginRunDto;

impl PluginService {
    /// [`Self::run_command`] with the page on screen, so the reply carries the
    /// renders the undo step is built from. Blocks until the run is done,
    /// which can be seconds: call it from the blocking pool, with no lock.
    pub fn run_command_on_page(
        &self,
        plugin_id: String,
        command_id: String,
        page: Option<NodeId>,
    ) -> Result<PluginRunDto, String> {
        let (reply, rx) = mpsc::channel();
        self.tx
            .send(PluginRequest::RunCommand {
                plugin_id,
                command_id,
                page,
                reply,
            })
            .map_err(|_| "plugin host unavailable".to_string())?;
        rx.recv()
            .map_err(|_| "plugin host did not reply".to_string())?
    }

    /// [`Self::sync_hooks`] with the page on screen, for the undo step.
    pub fn sync_hooks_on_page(&self, page: Option<NodeId>) -> SyncHooksOutcome {
        let (reply, rx) = mpsc::channel();
        if self
            .tx
            .send(PluginRequest::SyncHooks { page, reply })
            .is_err()
        {
            return SyncHooksOutcome::default();
        }
        rx.recv().unwrap_or_default()
    }

    /// [`Self::bridge_command`] with the page on screen, for the undo step.
    pub fn bridge_command_on_page(
        &self,
        plugin_id: String,
        slug: String,
        command: String,
        args_json: String,
        page: Option<NodeId>,
    ) -> Result<BridgeCommandOutcome, String> {
        let (reply, rx) = mpsc::channel();
        self.tx
            .send(PluginRequest::BridgeCommand {
                plugin_id,
                slug,
                command,
                args_json,
                page,
                reply,
            })
            .map_err(|_| "plugin host unavailable".to_string())?;
        rx.recv()
            .map_err(|_| "plugin host did not reply".to_string())?
    }
}
