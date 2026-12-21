//! Bootstrap and timer runs: commands nobody is watching, run by the plugin
//! thread on its own schedule.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use outl_core::hlc::HlcGenerator;
use outl_core::workspace::Workspace;
use outl_plugins::PluginHost;
use parking_lot::Mutex;
use tracing::warn;

use crate::host::StorageRootProvider;
use crate::plugin_service::PluginRunNotifier;

/// Timers run only with plugins loaded, the app in the foreground and a
/// workspace open.
pub(super) fn timers_may_run(
    loaded_root: &Option<PathBuf>,
    foreground: &AtomicBool,
    workspace: &Mutex<Option<Workspace>>,
) -> bool {
    loaded_root.is_some() && foreground.load(Ordering::Acquire) && workspace.lock().is_some()
}

/// What a bootstrap or timer run needs, borrowed from the thread.
pub(super) struct Background<'a, R> {
    pub(super) workspace: &'a Arc<Mutex<Option<Workspace>>>,
    pub(super) storage_root: &'a R,
    pub(super) hlc: &'a HlcGenerator,
    pub(super) notifier: &'a PluginRunNotifier,
}

impl<R: StorageRootProvider> Background<'_, R> {
    /// Run every bootstrap command, in order. A failing one never stops the
    /// rest.
    pub(super) fn bootstrap(&self, host: &mut PluginHost) {
        for (plugin, command) in host.bootstrap_commands() {
            self.run(host, &plugin, &command);
        }
    }

    /// Run the timers due at `now`.
    pub(super) fn timers(&self, host: &mut PluginHost, now: Instant) {
        for (plugin, command) in host.due_timers(now) {
            self.run(host, &plugin, &command);
        }
    }

    /// Run one command nobody is watching: its toasts are logged, never
    /// shown, and the client hears about it only when something changed.
    fn run(&self, host: &mut PluginHost, plugin: &str, command: &str) {
        let dto = match super::runs::run_command(
            host,
            self.workspace,
            self.storage_root,
            self.hlc,
            plugin,
            command,
            None,
        ) {
            Ok(dto) => dto,
            Err(e) => {
                warn!("plugin {plugin} background command {command} failed: {e}");
                return;
            }
        };
        for note in &dto.notifications {
            tracing::info!("plugin {plugin} command {command}: {note}");
        }
        for error in &dto.errors {
            warn!("plugin {plugin} command {command}: {error}");
        }
        if dto.applied > 0 || !dto.errors.is_empty() {
            (self.notifier)(&dto);
        }
    }
}
