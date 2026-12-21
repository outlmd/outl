//! Plugin `bootstrap` commands and `timer` ticks for the TUI.
//!
//! The TUI has no plugin thread: the host lives in `App` and runs on the
//! event loop. The loop calls these once per iteration (keypress or idle
//! poll timeout). A blocking command stalls the TUI up to the plugin
//! timeout, which is the cost of not owning a thread here.
//!
//! Neither runs in Insert mode: a run that mutates the workspace
//! reprojects and reparses the page, which would clobber the in-flight
//! buffer. The tick is not consumed, so it fires on the first Normal
//! iteration after the user leaves Insert.

use crate::state::{App, Mode, ToastKind};
use std::time::Instant;

impl App {
    /// Run every `contributes.bootstrap` command once per fresh host
    /// load. Idempotent until [`App::load_plugins`] rebuilds the host.
    pub(crate) fn run_plugin_bootstrap(&mut self) {
        if self.bootstrap_done || matches!(self.mode, Mode::Insert { .. }) {
            return;
        }
        let Some(host) = &self.plugin_host else {
            return;
        };
        let commands = host.bootstrap_commands();
        self.bootstrap_done = true;
        for (plugin_id, command_id) in commands {
            self.run_background_command(&plugin_id, &command_id);
        }
    }

    /// Run the timers that are due at `now`. The host's first call
    /// builds the schedule, so the first run is one interval after load.
    pub(crate) fn run_due_plugin_timers(&mut self, now: Instant) {
        if matches!(self.mode, Mode::Insert { .. }) {
            return;
        }
        let Some(host) = self.plugin_host.as_mut() else {
            return;
        };
        for (plugin_id, command_id) in host.due_timers(now) {
            self.run_background_command(&plugin_id, &command_id);
        }
    }

    /// Run a command, toasting a failure only when it newly starts
    /// failing; a success clears the mark.
    fn run_background_command(&mut self, plugin_id: &str, command_id: &str) {
        let key = (plugin_id.to_string(), command_id.to_string());
        let ok = self.run_plugin_command_inner(plugin_id, command_id, false);
        if ok {
            self.failing_background_commands.remove(&key);
        } else if self.failing_background_commands.insert(key) {
            self.toast(
                ToastKind::Error,
                format!("plugin {plugin_id}: {command_id} failed"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::actions::block::insert::InsertCursor;
    use crate::state::{App, Mode};
    use outl_core::id::ActorId;
    use outl_core::Workspace;
    use std::path::Path;
    use std::time::{Duration, Instant};
    use tempfile::TempDir;

    fn write_plugin(root: &Path, body: &str) {
        let dir = root.join(".outl/plugins/_dev/ticker");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("plugin.json"),
            br#"{
                "id": "run.avelino.ticker",
                "name": "Ticker",
                "version": "1.0.0",
                "api": "^1.0",
                "main": "index.js",
                "capabilities": ["slash-command", "bootstrap", "timer"],
                "permissions": ["read-page"],
                "contributes": {
                    "commands": [{ "id": "tick", "title": "Tick" }],
                    "bootstrap": ["tick"],
                    "timers": [{ "command": "tick", "every": "60s" }]
                }
            }"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("index.js"),
            format!(
                "globalThis.__outl_register({{ activate(ctx) {{ \
                 ctx.commands.register('tick', () => {{ {body} }}); }} }});"
            ),
        )
        .unwrap();
    }

    fn app_with(root: &TempDir) -> App {
        let actor = ActorId::new();
        let ws = Workspace::open_in_memory(actor).unwrap();
        App::new_for_tests(
            root.path().to_path_buf(),
            ws,
            actor,
            crate::theme::default_theme(),
            false,
        )
        .unwrap()
    }

    fn toasts(app: &App, needle: &str) -> usize {
        app.toasts
            .iter()
            .filter(|t| t.message.contains(needle))
            .count()
    }

    const NOTIFY: &str = "ctx.ui.notify('tick ran');";

    #[test]
    fn bootstrap_runs_once() {
        let dir = TempDir::new().unwrap();
        write_plugin(dir.path(), NOTIFY);
        let mut app = app_with(&dir);

        app.run_plugin_bootstrap();
        assert_eq!(toasts(&app, "tick ran"), 1);
        app.run_plugin_bootstrap();
        assert_eq!(toasts(&app, "tick ran"), 1, "second call is a no-op");

        app.load_plugins();
        app.run_plugin_bootstrap();
        assert_eq!(toasts(&app, "tick ran"), 2, "a host rebuild re-arms it");
    }

    #[test]
    fn timer_runs_when_due() {
        let dir = TempDir::new().unwrap();
        write_plugin(dir.path(), NOTIFY);
        let mut app = app_with(&dir);

        let t0 = Instant::now();
        app.run_due_plugin_timers(t0);
        assert_eq!(toasts(&app, "tick ran"), 0, "first due is load + every");
        app.run_due_plugin_timers(t0 + Duration::from_secs(61));
        assert_eq!(toasts(&app, "tick ran"), 1);
        app.run_due_plugin_timers(t0 + Duration::from_secs(62));
        assert_eq!(
            toasts(&app, "tick ran"),
            1,
            "next due is a full interval later"
        );
    }

    #[test]
    fn timer_waits_while_in_insert_mode() {
        let dir = TempDir::new().unwrap();
        write_plugin(dir.path(), NOTIFY);
        let mut app = app_with(&dir);

        let t0 = Instant::now();
        app.run_due_plugin_timers(t0);
        let due = t0 + Duration::from_secs(61);
        crate::actions::page_test_support::seed(&mut app);
        app.enter_insert(InsertCursor::AtCursor);
        assert!(
            matches!(app.mode, Mode::Insert { .. }),
            "fixture is in Insert"
        );
        app.run_due_plugin_timers(due);
        app.run_plugin_bootstrap();
        assert_eq!(toasts(&app, "tick ran"), 0, "nothing runs in Insert");

        app.mode = Mode::Normal;
        app.run_due_plugin_timers(due);
        app.run_plugin_bootstrap();
        assert_eq!(
            toasts(&app, "tick ran"),
            2,
            "tick and bootstrap both pending"
        );
    }

    #[test]
    fn failing_timer_toasts_once() {
        let dir = TempDir::new().unwrap();
        write_plugin(dir.path(), "throw new Error('boom');");
        let mut app = app_with(&dir);

        let t0 = Instant::now();
        app.run_due_plugin_timers(t0);
        app.run_due_plugin_timers(t0 + Duration::from_secs(61));
        app.run_due_plugin_timers(t0 + Duration::from_secs(122));
        assert_eq!(toasts(&app, "tick failed"), 1);
    }
}
