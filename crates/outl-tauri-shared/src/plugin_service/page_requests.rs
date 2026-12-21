//! The `*_on_page` variants of the plugin requests: the same call with the page
//! on screen, so the reply carries the renders the undo step is built from.
//! They block until the run is done (seconds), so call them from the blocking
//! pool with no lock held. None of them waits forever: see [`super::wait`].

use outl_core::id::NodeId;

use super::{
    BridgeCommandOutcome, PluginRequest, PluginService, SyncHooksOutcome, Unanswered, Wait,
};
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
        self.ask(Wait::Run, |reply| PluginRequest::RunCommand {
            plugin_id,
            command_id,
            page,
            reply,
        })
        .map_err(Unanswered::into_message)?
    }

    /// [`Self::sync_hooks`] with the page on screen, for the undo step.
    pub fn sync_hooks_on_page(&self, page: Option<NodeId>) -> SyncHooksOutcome {
        self.ask(Wait::Quick, |reply| PluginRequest::SyncHooks {
            page,
            reply,
        })
        .unwrap_or_else(Unanswered::or_default)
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
        self.ask(Wait::Run, |reply| PluginRequest::BridgeCommand {
            plugin_id,
            slug,
            command,
            args_json,
            page,
            reply,
        })
        .map_err(Unanswered::into_message)?
    }
}
