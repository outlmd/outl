//! What a client can do about a plugin the device paused (see
//! [`outl_plugins::health`]).

use super::{PluginRequest, PluginService, Wait};
use crate::plugin_service::Unanswered;

impl PluginService {
    /// The device's record of each plugin's stops and crashes.
    pub fn health(&self) -> &outl_plugins::health::HealthStore {
        &self.limits.health
    }

    /// Lift a plugin's pause and load it again. Refused while the turn that hung
    /// is still running: its thread is spinning, and a second one would join it.
    ///
    /// The pause has to be lifted before the reload, because the loader skips a
    /// paused plugin. If the reload then cannot happen (another plugin holds the
    /// thread, or it is stuck) the plugin was never loaded, so the pause goes
    /// back: otherwise the Resume button would vanish from a plugin that is
    /// still not running.
    pub fn resume(&self, id: &str) -> Result<(), String> {
        let health = &self.limits.health;
        let was_paused = health.is_paused(id);
        health.resume(id)?;
        let reloaded = self
            .ask(Wait::Run, |reply| PluginRequest::Reload { reply })
            .map_err(Unanswered::into_message)
            .and_then(|done| done);
        if reloaded.is_err() {
            if let Some(pause) = was_paused {
                health.restore_pause(id, pause);
            }
        }
        reloaded
    }

    /// The app is quitting on purpose: whatever plugin turn is running ends
    /// with it, and that is not a crash.
    pub fn shutdown(&self) {
        self.limits.health.shutdown();
    }

    /// The mobile app went to the background (`true`) or came back (`false`).
    pub(super) fn set_suspended(&self, suspended: bool) {
        if suspended {
            self.limits.health.suspend();
        } else {
            self.limits.health.unsuspend();
        }
    }
}
