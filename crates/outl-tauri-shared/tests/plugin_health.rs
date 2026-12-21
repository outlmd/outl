//! A plugin the device keeps stopping is paused, told to the user, and brought
//! back by Resume, through the real service and plugin thread.
//!
//! Budgets are tens of milliseconds. The one spin that no host call can stop is
//! the fault for the hang test, and the files the tests read are the device's
//! record, not a sleep.

mod plugin_run_support;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use outl_actions::{append_block, open_or_create_page, PageKind};
use outl_core::hlc::HlcGenerator;
use outl_core::id::ActorId;
use outl_core::workspace::Workspace;
use outl_plugins::health::HealthStore;
use outl_plugins::limits::TurnKind;
use outl_tauri_shared::{PluginLimits, PluginRunNotifier, PluginService, WaitPolicy};
use parking_lot::Mutex;
use plugin_run_support::{capabilities, open_at};
use tempfile::TempDir;

const ID: &str = "run.avelino.health";
const BOUND: Duration = Duration::from_secs(30);

fn write_plugin(root: &Path) {
    let dir = root.join(".outl/plugins/_dev/health");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("plugin.json"),
        format!(
            r#"{{
            "id": "{ID}", "name": "Healthy", "version": "1.0.0", "api": "^1.0", "main": "index.js",
            "capabilities": ["slash-command"],
            "permissions": ["read-page"],
            "contributes": {{ "commands": [
                {{ "id": "loop", "title": "Loop" }},
                {{ "id": "ok", "title": "Ok" }},
                {{ "id": "spin", "title": "Spin" }}
            ] }}
        }}"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("index.js"),
        r#"globalThis.__outl_register({ activate(ctx) {
    ctx.commands.register('loop', () => { for (;;) ctx.config.get(); });
    ctx.commands.register('ok', () => { ctx.ui.notify('fine'); });
    // No host call: the clock cannot stop it.
    ctx.commands.register('spin', () => {
        const end = Date.now() + 1500;
        while (Date.now() < end) {}
    });
} });"#,
    )
    .unwrap();
}

struct Rig {
    _dir: TempDir,
    health_dir: std::path::PathBuf,
    svc: PluginService,
    told: Arc<Mutex<Vec<String>>>,
}

fn rig_with(
    health_dir: &Path,
    budget: Duration,
    slack: Duration,
    setup: impl FnOnce(&Path),
) -> Rig {
    let wait = WaitPolicy {
        slack,
        quick: BOUND,
        run: BOUND,
        poll: Duration::from_millis(10),
    };
    rig_waiting(health_dir, budget, wait, setup)
}

fn rig_waiting(
    health_dir: &Path,
    budget: Duration,
    wait: WaitPolicy,
    setup: impl FnOnce(&Path),
) -> Rig {
    let dir = TempDir::new().unwrap();
    let root = dir.path().to_path_buf();
    write_plugin(&root);
    setup(&root);
    let actor = ActorId::new();
    let hlc = HlcGenerator::new(actor);
    let mut ws = open_at(&root, actor);
    let one = open_or_create_page(&mut ws, &hlc, "one", "One", PageKind::Page).unwrap();
    append_block(&mut ws, &hlc, Some(one), Some("user")).unwrap();
    let workspace = Arc::new(Mutex::new(Some::<Workspace>(ws)));
    let told = Arc::new(Mutex::new(Vec::new()));
    let sink = told.clone();
    let notifier: PluginRunNotifier = Arc::new(move |run| sink.lock().extend(run.errors.clone()));
    let svc = PluginService::spawn_limited(
        "desktop",
        capabilities,
        workspace,
        root,
        hlc,
        notifier,
        Arc::new(Instant::now),
        PluginLimits {
            budgets: vec![(TurnKind::Command, budget)],
            wait,
            health: HealthStore::open(Some(health_dir.to_path_buf())),
        },
    );
    let rig = Rig {
        _dir: dir,
        health_dir: health_dir.to_path_buf(),
        svc,
        told,
    };
    // A paused plugin never loads, so there is nothing to wait for then.
    let paused_before = std::fs::read_dir(health_dir)
        .map(|d| {
            d.flatten().any(|e| {
                std::fs::read_to_string(e.path()).is_ok_and(|t| t.contains("\"paused\":{"))
            })
        })
        .unwrap_or(false);
    let give_up = Instant::now() + BOUND;
    while !paused_before && rig.svc.list_commands().is_empty() {
        assert!(Instant::now() < give_up, "the plugin never loaded");
    }
    rig
}

fn rig(health_dir: &Path) -> Rig {
    rig_with(
        health_dir,
        Duration::from_millis(50),
        Duration::from_secs(5),
        |_| {},
    )
}

fn record(r: &Rig) -> String {
    std::fs::read_to_string(r.health_dir.join(format!("{ID}.json"))).unwrap_or_default()
}

#[test]
fn a_plugin_stopped_three_times_is_paused_and_resume_brings_it_back() {
    let tmp = TempDir::new().unwrap();
    let rig = rig(tmp.path());

    for n in 1..=2 {
        let run = rig.svc.run_command(ID.into(), "loop".into()).unwrap();
        assert!(
            run.errors[0].contains(&format!("Stopped {n} of 3")),
            "{:?}",
            run.errors
        );
    }
    let third = rig.svc.run_command(ID.into(), "loop".into()).unwrap();
    assert!(
        third.errors[0].contains("so it is paused"),
        "{:?}",
        third.errors
    );

    let err = rig.svc.run_command(ID.into(), "ok".into()).unwrap_err();
    assert!(
        err.contains("Healthy (run.avelino.health) is paused"),
        "{err}"
    );

    // The pause is on disk: it survives a restart of the app.
    assert!(record(&rig).contains("\"paused\":{"), "{}", record(&rig));

    rig.svc.resume(ID).unwrap();
    let ok = rig.svc.run_command(ID.into(), "ok".into()).unwrap();
    assert_eq!(ok.notifications, vec!["fine"]);
    assert!(!rig.svc.list_commands().is_empty());
}

#[test]
fn a_paused_plugin_stays_paused_across_a_restart_until_resumed() {
    let tmp = TempDir::new().unwrap();
    {
        let first = rig(tmp.path());
        for _ in 0..3 {
            first.svc.run_command(ID.into(), "loop".into()).unwrap();
        }
    }
    let second = rig(tmp.path());
    // Nothing loaded, so the first request that needs a plugin is told why.
    let err = second.svc.run_command(ID.into(), "ok".into()).unwrap_err();
    assert!(err.contains("is paused"), "{err}");
    assert!(second.svc.list_commands().is_empty());
}

#[test]
fn a_marker_a_dead_process_left_is_told_to_the_user_by_plugin() {
    let tmp = TempDir::new().unwrap();
    // The last process died inside a turn of the plugin.
    let before = HealthStore::open(Some(tmp.path().to_path_buf()));
    before.begin_turn(ID, TurnKind::Command);
    drop(before);

    let rig = rig(tmp.path());

    let told = rig.told.lock().clone();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains(ID), "names the plugin: {}", told[0]);
    assert!(told[0].contains("outl last ended"), "{}", told[0]);
    // One crash is a notice, not a pause.
    assert_eq!(
        rig.svc
            .run_command(ID.into(), "ok".into())
            .unwrap()
            .notifications,
        vec!["fine"]
    );
}

#[test]
fn a_clean_shutdown_leaves_no_marker_and_background_marks_the_turn_suspended() {
    let tmp = TempDir::new().unwrap();
    let rig = rig(tmp.path());
    rig.svc.run_command(ID.into(), "ok".into()).unwrap();
    rig.svc.health().begin_turn(ID, TurnKind::Command); // a turn in flight

    rig.svc.set_foreground(false);
    assert!(
        record(&rig).contains("\"suspended\":true"),
        "{}",
        record(&rig)
    );
    rig.svc.set_foreground(true);
    assert!(
        record(&rig).contains("\"suspended\":false"),
        "{}",
        record(&rig)
    );

    rig.svc.shutdown();
    assert!(
        record(&rig).contains("\"in_turn\":null"),
        "{}",
        record(&rig)
    );
}

#[test]
fn a_hung_turn_is_a_crash_on_the_record_once_a_caller_has_called_it_stuck() {
    let tmp = TempDir::new().unwrap();
    let rig = rig_with(
        tmp.path(),
        Duration::from_millis(100),
        Duration::from_millis(100),
        |_| {},
    );

    let err = rig.svc.run_command(ID.into(), "spin".into()).unwrap_err();
    assert!(err.contains("stopped responding"), "{err}");

    assert!(
        record(&rig).contains("\"counted_hung\":true"),
        "the hang is on the record while the turn still spins: {}",
        record(&rig)
    );
}

#[test]
fn a_hung_turn_that_ends_by_itself_keeps_its_crash_on_the_record() {
    let tmp = TempDir::new().unwrap();
    let rig = rig_with(
        tmp.path(),
        Duration::from_millis(100),
        Duration::from_millis(100),
        |_| {},
    );
    rig.svc.run_command(ID.into(), "spin".into()).unwrap_err();
    assert!(record(&rig).contains("\"counted_hung\":true"));

    // The spin ends by itself, with no host call after it.
    let give_up = Instant::now() + BOUND;
    while record(&rig).contains("\"in_turn\":{") {
        assert!(Instant::now() < give_up, "the turn never ended");
    }

    let after = record(&rig);
    assert!(
        after.contains("\"crashes\":{\"command\":1}"),
        "a late end is a stop, not a clean turn that erases the hang: {after}"
    );
    assert!(after.contains("\"strikes\":{\"command\":1}"), "{after}");
}

const OTHER: &str = "run.avelino.other";

/// A second plugin whose `spin` holds the plugin thread for a while.
fn write_other(root: &Path) {
    let dir = root.join(".outl/plugins/_dev/other");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("plugin.json"),
        format!(
            r#"{{ "id": "{OTHER}", "name": "Other", "version": "1.0.0", "api": "^1.0",
            "main": "index.js", "capabilities": ["slash-command"], "permissions": ["read-page"],
            "contributes": {{ "commands": [{{ "id": "spin", "title": "Spin" }}] }} }}"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("index.js"),
        r#"globalThis.__outl_register({ activate(ctx) {
    ctx.commands.register('spin', () => {
        const end = Date.now() + 1500;
        while (Date.now() < end) {}
    });
} });"#,
    )
    .unwrap();
}

/// Wait until the turn of `id` is on the device's record.
fn wait_for_turn_of(rig: &Rig, id: &str) {
    let path = rig.health_dir.join(format!("{id}.json"));
    let give_up = Instant::now() + BOUND;
    while !std::fs::read_to_string(&path).is_ok_and(|t| t.contains("\"in_turn\":{")) {
        assert!(Instant::now() < give_up, "{id} never started");
    }
}

#[test]
fn a_resume_that_could_not_reload_leaves_the_plugin_paused() {
    let tmp = TempDir::new().unwrap();
    let wait = WaitPolicy {
        slack: Duration::from_secs(5),
        quick: BOUND,
        run: Duration::from_millis(100),
        poll: Duration::from_millis(10),
    };
    let rig = rig_waiting(tmp.path(), Duration::from_millis(50), wait, write_other);
    for _ in 0..3 {
        rig.svc.run_command(ID.into(), "loop".into()).unwrap();
    }
    assert!(rig.svc.health().is_paused(ID).is_some());

    // Another plugin holds the thread when the user clicks Resume.
    let svc = rig.svc.clone();
    let busy = std::thread::spawn(move || svc.run_command(OTHER.into(), "spin".into()));
    wait_for_turn_of(&rig, OTHER);
    let err = rig.svc.resume(ID).unwrap_err();

    assert!(err.contains("Other"), "names who is running: {err}");
    assert!(
        rig.svc.health().is_paused(ID).is_some(),
        "the plugin was never loaded, so it must not look resumed"
    );
    busy.join().unwrap().ok();

    // When the thread is free, Resume works.
    rig.svc.resume(ID).unwrap();
    assert!(rig.svc.health().is_paused(ID).is_none());
    assert_eq!(
        rig.svc
            .run_command(ID.into(), "ok".into())
            .unwrap()
            .notifications,
        vec!["fine"]
    );
}

#[test]
fn uninstalling_a_plugin_forgets_its_strikes_and_its_pause() {
    let tmp = TempDir::new().unwrap();
    let rig = rig(tmp.path());
    for _ in 0..3 {
        rig.svc.run_command(ID.into(), "loop".into()).unwrap();
    }
    assert!(rig.svc.health().is_paused(ID).is_some());

    // The plugin sits in the dev folder, which `uninstall` does not touch, so
    // this is the record of a plugin that was removed and installed again.
    let _ = rig.svc.uninstall(ID.into());

    assert!(
        rig.svc.health().is_paused(ID).is_none(),
        "a fresh install is not the old one's record"
    );
    assert!(!record(&rig).contains("\"paused\":{"), "{}", record(&rig));
}
