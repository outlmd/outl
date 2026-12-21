//! No caller waits forever on the plugin thread, and none is told a healthy
//! plugin is broken.
//!
//! Two faults, two answers. A healthy plugin mid-turn (parked on a held
//! loopback response, well inside its budget) makes the caller behind it get
//! "busy", naming the plugin. A turn that runs past its budget plus slack (a
//! pure-CPU spin no host call can interrupt) makes every caller get "stopped
//! responding" at once. Either way the request of a caller that left must not
//! run later. Budgets, slack and waits are tens of milliseconds; the held
//! response and the spin are the faults, and nothing sleeps to synchronise.

mod plugin_run_support;

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex as StdMutex};
use std::time::{Duration, Instant};

use outl_actions::tree::children_of;
use outl_actions::{append_block, open_or_create_page, PageKind};
use outl_core::hlc::HlcGenerator;
use outl_core::id::ActorId;
use outl_core::workspace::Workspace;
use outl_plugins::limits::TurnKind;
use outl_tauri_shared::{PluginLimits, PluginService, StorageRootProvider, WaitPolicy};
use parking_lot::Mutex;
use plugin_run_support::{capabilities, open_at, serve, Server};
use tempfile::TempDir;

const ID: &str = "run.avelino.wait";
/// Plugin name as the user reads it.
const WHO: &str = "Waiter (run.avelino.wait)";
const SPIN_MS: u64 = 2000;
/// Far longer than any answer here should take, short enough to fail a hang.
const BOUND: Duration = Duration::from_secs(30);

fn write_plugin(root: &Path, port: u16) {
    let dir = root.join(".outl/plugins/_dev/wait");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("plugin.json"),
        format!(
            r#"{{
            "id": "{ID}", "name": "Waiter", "version": "1.0.0", "api": "^1.0", "main": "index.js",
            "capabilities": ["slash-command"],
            "permissions": ["read-page", "write-page", "submit-op", "network:127.0.0.1"],
            "contributes": {{ "commands": [
                {{ "id": "hold", "title": "Hold" }},
                {{ "id": "spin", "title": "Spin" }},
                {{ "id": "touch", "title": "Touch" }}
            ] }}
        }}"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("index.js"),
        format!(
            r#"globalThis.__outl_register({{ activate(ctx) {{
    ctx.commands.register('hold', () => {{
        const r = ctx.net.fetch('http://127.0.0.1:{port}/hold', {{ timeoutMs: 20000 }});
        ctx.page.appendTree('one', [{{ text: 'held ' + r.status }}]);
    }});
    // No host call, so the clock cannot stop it: it ends when it ends.
    ctx.commands.register('spin', () => {{
        const end = Date.now() + {SPIN_MS};
        while (Date.now() < end) {{}}
    }});
    ctx.commands.register('touch', () => {{
        ctx.page.appendTree('one', [{{ text: 'touched' }}]);
    }});
}} }});"#
        ),
    )
    .unwrap();
}

struct Rig {
    _dir: TempDir,
    svc: PluginService,
    workspace: Arc<Mutex<Option<Workspace>>>,
    server: Server,
}

/// A storage root that parks the plugin thread, outside any plugin's JS, for as
/// long as the test says: the fault of a thread that is stuck on something that
/// is not a turn (a lock, a disk, a load).
#[derive(Clone)]
struct Parkable {
    root: PathBuf,
    parked: Arc<(StdMutex<bool>, Condvar)>,
}

impl Parkable {
    fn park(&self) {
        *self.parked.0.lock().unwrap() = true;
    }

    fn release(&self) {
        *self.parked.0.lock().unwrap() = false;
        self.parked.1.notify_all();
    }
}

impl StorageRootProvider for Parkable {
    fn current(&self) -> Option<PathBuf> {
        let (flag, cv) = &*self.parked;
        let (_guard, timeout) = cv
            .wait_timeout_while(flag.lock().unwrap(), BOUND, |parked| *parked)
            .unwrap();
        assert!(!timeout.timed_out(), "the test never released the thread");
        Some(self.root.clone())
    }
}

impl Rig {
    fn new(limits: PluginLimits) -> Self {
        Self::with_root(limits, |root| root)
    }

    fn with_root<R: StorageRootProvider>(
        limits: PluginLimits,
        make_root: impl FnOnce(PathBuf) -> R,
    ) -> Self {
        let dir = TempDir::new().unwrap();
        let root = dir.path().to_path_buf();
        let server = serve();
        write_plugin(&root, server.port);
        let actor = ActorId::new();
        let hlc = HlcGenerator::new(actor);
        let mut ws = open_at(&root, actor);
        let one = open_or_create_page(&mut ws, &hlc, "one", "One", PageKind::Page).unwrap();
        append_block(&mut ws, &hlc, Some(one), Some("user")).unwrap();
        let workspace = Arc::new(Mutex::new(Some(ws)));
        let svc = PluginService::spawn_limited(
            "desktop",
            capabilities,
            workspace.clone(),
            make_root(root),
            hlc,
            Arc::new(|_| {}),
            Arc::new(Instant::now),
            limits,
        );
        let rig = Self {
            _dir: dir,
            svc,
            workspace,
            server,
        };
        rig.until_serving();
        rig
    }

    /// The first request loads the plugin, which a slow machine may take longer
    /// than a test's short wait: ask until the commands are there.
    fn until_serving(&self) {
        let give_up = Instant::now() + BOUND;
        while self.svc.list_commands().is_empty() {
            assert!(Instant::now() < give_up, "the plugin never loaded");
        }
    }

    fn texts(&self) -> Vec<String> {
        let guard = self.workspace.lock();
        let ws = guard.as_ref().unwrap();
        let page = outl_actions::page::find_by_slug(ws, "one").unwrap();
        children_of(ws, page)
            .into_iter()
            .map(|(id, _)| ws.block_text(id).unwrap_or_default())
            .collect()
    }
}

fn limits(budget: Duration, slack: Duration, wait: Duration) -> PluginLimits {
    PluginLimits {
        budgets: vec![(TurnKind::Command, budget)],
        wait: WaitPolicy {
            slack,
            quick: wait,
            run: wait,
            poll: Duration::from_millis(10),
        },
        ..PluginLimits::default()
    }
}

#[test]
fn a_caller_behind_a_healthy_long_run_is_told_busy_and_its_request_never_runs() {
    // The held fetch is well inside the default 120 s budget.
    let rig = Rig::new(limits(
        Duration::from_secs(120),
        Duration::from_secs(10),
        Duration::from_millis(300),
    ));
    let svc = rig.svc.clone();
    let hold = std::thread::spawn(move || svc.run_command(ID.into(), "hold".into()));
    rig.server
        .started
        .recv_timeout(BOUND)
        .expect("the plugin's request reached the server");

    let began = Instant::now();
    let touched = rig.svc.run_command(ID.into(), "touch".into());
    let answered_in = began.elapsed();
    let err = touched.expect_err("the request waited behind a long run");
    assert!(err.contains(WHO), "names the plugin that is running: {err}");
    assert!(err.contains("still running"), "{err}");
    assert!(
        !err.contains("stopped responding"),
        "busy is not stuck: {err}"
    );
    assert!(answered_in < Duration::from_secs(5), "{answered_in:?}");
    assert!(
        rig.svc.list_commands().is_empty(),
        "a menu does not wait for it either"
    );

    rig.server.release.send(()).unwrap();
    let held = hold.join().unwrap().expect("the long run itself is fine");
    assert_eq!(held.errors, Vec::<String>::new());

    // Requests are served in order: once this answers, a request that was left
    // in line would already have run.
    assert!(!rig.svc.list_commands().is_empty(), "no strike, no mark");
    assert_eq!(
        rig.texts(),
        ["user", "held 200"],
        "the cancelled touch did not run after the caller left"
    );
    rig.svc
        .run_command(ID.into(), "touch".into())
        .expect("the plugin still works");
    assert_eq!(rig.texts(), ["user", "held 200", "touched"]);
}

#[test]
fn a_turn_past_its_budget_and_slack_is_stuck_for_every_caller_until_it_ends() {
    // The wait is long, so only "stuck" can end these calls early.
    let rig = Rig::new(limits(
        Duration::from_millis(100),
        Duration::from_millis(100),
        BOUND,
    ));

    let began = Instant::now();
    let spun = rig.svc.run_command(ID.into(), "spin".into());
    let err = spun.expect_err("the spinning caller is not left waiting");
    assert!(
        began.elapsed() < Duration::from_millis(SPIN_MS - 500),
        "answered while it still spins: {:?}",
        began.elapsed()
    );
    assert!(
        err.contains(&format!("{WHO} stopped responding")),
        "names the plugin: {err}"
    );

    // A caller that arrives later is told at once, not queued behind it.
    let began = Instant::now();
    let err = rig
        .svc
        .run_command(ID.into(), "touch".into())
        .expect_err("stuck");
    assert!(err.contains(&format!("{WHO} stopped responding")), "{err}");
    assert!(
        began.elapsed() < Duration::from_millis(SPIN_MS - 500),
        "{:?}",
        began.elapsed()
    );

    // Stuck is the clock's reading, not a mark: once the spin ends the host
    // serves again, and the request that was turned away did not run.
    rig.until_serving();
    assert_eq!(rig.texts(), ["user"], "the turned away touch never ran");
    rig.svc
        .run_command(ID.into(), "touch".into())
        .expect("the plugin works again");
    assert_eq!(rig.texts(), ["user", "touched"]);
}

#[test]
fn a_thread_stuck_outside_any_turn_is_stuck_after_its_requests_budget_and_slack() {
    // No plugin JS is running, so only the request's own clock can tell.
    let parkable = Arc::new(StdMutex::new(None::<Parkable>));
    let seen = parkable.clone();
    let rig = Rig::with_root(
        limits(
            Duration::from_millis(100),
            Duration::from_millis(100),
            BOUND,
        ),
        move |root| {
            let p = Parkable {
                root,
                parked: Arc::new((StdMutex::new(false), Condvar::new())),
            };
            *seen.lock().unwrap() = Some(p.clone());
            p
        },
    );
    let park = parkable.lock().unwrap().clone().unwrap();

    park.park();
    let svc = rig.svc.clone();
    let (answer, answered) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = answer.send(svc.run_command(ID.into(), "touch".into()));
    });
    let outcome = answered.recv_timeout(Duration::from_secs(10));
    park.release();

    let err = outcome
        .expect("the caller was answered while the thread was parked")
        .expect_err("stuck");
    assert!(
        err.contains(&format!("{ID} stopped responding")),
        "names the plugin its request runs: {err}"
    );
    // Back to normal once the thread is free; the turned away request is gone.
    rig.until_serving();
    assert_eq!(rig.texts(), ["user"]);
}
