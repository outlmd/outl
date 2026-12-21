//! Bootstrap and timer runs on the plugin thread, against a real
//! `PluginService`, a dev plugin and a fake clock.
//!
//! The schedule's arithmetic is `outl-plugins`' to test. This pins what the
//! thread adds: when bootstrap runs, that a timer waits a full interval after
//! each load, that a backgrounded app runs nothing, and what reaches the
//! notifier.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use outl_actions::tree::children_of;
use outl_core::hlc::HlcGenerator;
use outl_core::id::ActorId;
use outl_core::workspace::Workspace;
use outl_plugins::{Capability, ClientCapabilities};
use outl_tauri_shared::plugin_dto::PluginRunDto;
use outl_tauri_shared::PluginService;
use parking_lot::Mutex;
use tempfile::TempDir;

const BUNDLE: &str = r#"
    globalThis.__outl_register({
        activate(ctx) {
            ctx.commands.register('boot', () => {
                ctx.page.appendTree('log', [{ text: 'boot' }]);
                ctx.ui.notify('booted');
            });
            ctx.commands.register('tick', () => {
                ctx.page.appendTree('log', [{ text: 'tick' }]);
            });
            ctx.commands.register('quiet', () => {});
            ctx.commands.register('bad', () => { throw new Error('boom'); });
        }
    });
"#;

fn capabilities() -> ClientCapabilities {
    [
        Capability::SlashCommand,
        Capability::Bootstrap,
        Capability::Timer,
    ]
    .into_iter()
    .collect()
}

fn write_plugin(root: &Path, name: &str, contributes: &str) {
    let dir = root.join(".outl/plugins/_dev").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("plugin.json"),
        format!(
            r#"{{
                "id": "run.avelino.{name}",
                "name": "{name}",
                "version": "1.0.0",
                "api": "^1.0",
                "main": "index.js",
                "capabilities": ["slash-command", "bootstrap", "timer"],
                "permissions": ["read-page", "write-page", "submit-op", "read-op-log"],
                "contributes": {contributes}
            }}"#
        ),
    )
    .unwrap();
    std::fs::write(dir.join("index.js"), BUNDLE).unwrap();
}

const COMMANDS: &str = r#"[
    { "id": "boot", "title": "Boot" },
    { "id": "tick", "title": "Tick" },
    { "id": "quiet", "title": "Quiet" },
    { "id": "bad", "title": "Bad" }
]"#;

/// A plugin that bootstraps `boot` and ticks `tick` every minute.
fn write_syncer(root: &Path, name: &str) {
    write_plugin(
        root,
        name,
        &format!(
            r#"{{
                "commands": {COMMANDS},
                "bootstrap": ["boot"],
                "timers": [{{ "command": "tick", "every": "1m" }}]
            }}"#
        ),
    );
}

struct Harness {
    svc: PluginService,
    workspace: Arc<Mutex<Option<Workspace>>>,
    /// Seconds the fake clock is ahead of its start.
    offset: Arc<AtomicU64>,
    runs: Arc<Mutex<Vec<PluginRunDto>>>,
    /// How many times the thread read the clock.
    clock_reads: Arc<AtomicU64>,
}

impl Harness {
    fn open(root: &Path, open_workspace: bool) -> Self {
        std::fs::create_dir_all(root.join("ops")).unwrap();
        std::fs::create_dir_all(root.join("pages")).unwrap();
        let actor = ActorId::new();
        let hlc = HlcGenerator::new(actor);
        let slot = if open_workspace {
            let storage = outl_core::storage::JsonlStorage::open(root.join("ops"), actor).unwrap();
            Some(
                Workspace::open_with_storage(actor, Box::new(storage), Some(root.to_path_buf()))
                    .unwrap(),
            )
        } else {
            None
        };
        let workspace = Arc::new(Mutex::new(slot));
        let offset = Arc::new(AtomicU64::new(0));
        let runs = Arc::new(Mutex::new(Vec::new()));
        let start = Instant::now();
        let clock_reads = Arc::new(AtomicU64::new(0));
        let clock = {
            let offset = offset.clone();
            let clock_reads = clock_reads.clone();
            Arc::new(move || {
                clock_reads.fetch_add(1, Ordering::Relaxed);
                start + Duration::from_secs(offset.load(Ordering::Acquire))
            })
        };
        let notifier = {
            let runs = runs.clone();
            Arc::new(move |dto: &PluginRunDto| runs.lock().push(dto.clone()))
        };
        let svc = PluginService::spawn_with(
            "desktop",
            capabilities,
            workspace.clone(),
            root.to_path_buf(),
            hlc,
            notifier,
            clock,
        );
        Self {
            svc,
            workspace,
            offset,
            runs,
            clock_reads,
        }
    }

    fn advance(&self, secs: u64) {
        self.offset.fetch_add(secs, Ordering::AcqRel);
    }

    /// Ask for a timer evaluation and wait until the thread has done it
    /// (requests are served in order, so the next reply proves it).
    fn tick(&self) {
        self.svc.wake();
        self.svc.list_commands();
    }

    fn run_count(&self) -> usize {
        self.runs.lock().len()
    }

    /// Texts of the blocks on the `log` page, in order.
    fn log(&self) -> Vec<String> {
        let guard = self.workspace.lock();
        let ws = guard.as_ref().unwrap();
        let Some(page) = outl_actions::page::find_by_slug(ws, "log") else {
            return Vec::new();
        };
        children_of(ws, page)
            .into_iter()
            .map(|(id, _)| ws.block_text(id).unwrap_or_default())
            .collect()
    }
}

#[test]
fn bootstrap_runs_once_after_load_and_notifies() {
    let dir = TempDir::new().unwrap();
    write_syncer(dir.path(), "syncer");
    let h = Harness::open(dir.path(), true);

    h.svc.list_commands();
    assert_eq!(h.run_count(), 1);
    assert!(h.runs.lock()[0].applied > 0);
    assert_eq!(h.log(), ["boot"]);

    h.svc.list_commands();
    h.svc.list_commands();
    assert_eq!(
        h.run_count(),
        1,
        "a second request must not bootstrap again"
    );
}

#[test]
fn reload_runs_bootstrap_once_and_timer_one_interval_later() {
    let dir = TempDir::new().unwrap();
    write_syncer(dir.path(), "syncer");
    let h = Harness::open(dir.path(), true);
    h.svc.list_commands();
    h.advance(100);
    h.tick();
    assert_eq!(h.log(), ["boot", "tick"]);

    h.svc.reload().unwrap();
    h.svc.list_commands();
    assert_eq!(
        h.log(),
        ["boot", "tick", "boot"],
        "bootstrap again, no tick"
    );

    h.advance(59);
    h.tick();
    assert_eq!(h.log().len(), 3, "the interval restarts at the reload");
    h.advance(1);
    h.tick();
    assert_eq!(h.log(), ["boot", "tick", "boot", "tick"]);
}

#[test]
fn bootstrap_failure_does_not_block_other_plugins() {
    let dir = TempDir::new().unwrap();
    write_plugin(
        dir.path(),
        "broken",
        &format!(r#"{{ "commands": {COMMANDS}, "bootstrap": ["bad", "boot"] }}"#),
    );
    write_plugin(
        dir.path(),
        "healthy",
        &format!(r#"{{ "commands": {COMMANDS}, "bootstrap": ["boot"] }}"#),
    );
    let h = Harness::open(dir.path(), true);

    h.svc.list_commands();

    assert_eq!(h.log(), ["boot", "boot"], "both plugins still bootstrapped");
    assert!(
        !h.svc.list_commands().is_empty(),
        "thread still serving after a failed bootstrap"
    );
}

#[test]
fn due_timer_runs_and_collapses_missed_ticks() {
    let dir = TempDir::new().unwrap();
    write_syncer(dir.path(), "syncer");
    let h = Harness::open(dir.path(), true);
    h.svc.list_commands();

    h.advance(59);
    h.tick();
    assert_eq!(h.log(), ["boot"], "not due before one interval");

    h.advance(3600 * 5);
    h.tick();
    h.tick();
    assert_eq!(h.log(), ["boot", "tick"], "five hours of ticks run once");
    assert_eq!(h.run_count(), 2);

    h.advance(60);
    h.tick();
    assert_eq!(h.log(), ["boot", "tick", "tick"], "next due is now + every");
}

#[test]
fn a_run_that_changed_nothing_does_not_notify() {
    let dir = TempDir::new().unwrap();
    write_plugin(
        dir.path(),
        "idle",
        &format!(
            r#"{{
                "commands": {COMMANDS},
                "bootstrap": ["quiet"],
                "timers": [{{ "command": "quiet", "every": "1m" }}]
            }}"#
        ),
    );
    let h = Harness::open(dir.path(), true);
    h.svc.list_commands();
    h.advance(60);
    h.tick();

    assert_eq!(h.run_count(), 0);
}

#[test]
fn timer_skipped_while_backgrounded_then_runs_once_on_resume() {
    let dir = TempDir::new().unwrap();
    write_syncer(dir.path(), "syncer");
    let h = Harness::open(dir.path(), true);
    h.svc.list_commands();

    h.svc.set_foreground(false);
    h.advance(3600);
    h.tick();
    h.tick();
    assert_eq!(h.log(), ["boot"], "nothing runs in the background");

    h.svc.set_foreground(true);
    h.svc.list_commands();
    assert_eq!(h.log(), ["boot", "tick"], "one run on return");

    h.svc.set_foreground(true);
    h.svc.list_commands();
    assert_eq!(h.log().len(), 2, "already foreground: no extra evaluation");
}

#[test]
fn timer_waits_for_the_workspace_instead_of_failing_and_rescheduling() {
    let dir = TempDir::new().unwrap();
    write_syncer(dir.path(), "syncer");
    let h = Harness::open(dir.path(), true);
    h.svc.list_commands();

    let closed = h.workspace.lock().take();
    h.advance(3600);
    h.tick();
    *h.workspace.lock() = closed;
    h.tick();

    assert_eq!(
        h.log(),
        ["boot", "tick"],
        "the overdue timer was held, not spent on a failed run"
    );
}

#[test]
fn backgrounded_thread_with_overdue_timer_does_not_spin() {
    let dir = TempDir::new().unwrap();
    write_syncer(dir.path(), "syncer");
    let h = Harness::open(dir.path(), true);
    h.svc.list_commands();
    h.svc.set_foreground(false);
    h.advance(3600);
    h.svc.list_commands();

    let before = h.clock_reads.load(Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(300));
    let spins = h.clock_reads.load(Ordering::Relaxed) - before;

    assert!(spins < 10, "idle thread read the clock {spins} times");
}
