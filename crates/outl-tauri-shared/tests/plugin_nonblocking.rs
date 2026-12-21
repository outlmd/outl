//! A plugin run never holds the workspace while it waits.
//!
//! The command waits on a loopback HTTP response the test holds back, so the
//! run is provably "in flight" with the JS parked on the network. The user's
//! side (another thread taking the workspace lock and editing) has to get
//! through, the edit has to survive the plugin's apply, and a workspace that
//! was swapped meanwhile has to get nothing. Everything synchronises on
//! channels.

mod plugin_run_support;

use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use outl_core::id::ActorId;
use outl_tauri_shared::plugin_dto::PluginRunDto;
use outl_tauri_shared::workspace_reload::replay_from_disk;
use plugin_run_support::{open_at, Rig};
use tempfile::TempDir;

/// Longest the user's edit may wait for the workspace while a plugin run is
/// in flight. A run that held the lock would never answer inside it.
const USER_BOUND: Duration = Duration::from_secs(5);
const RUN_BOUND: Duration = Duration::from_secs(30);

type Reply = Receiver<Result<PluginRunDto, String>>;

/// `slow` on its own thread, so the test can act while it waits.
fn run_slow(rig: &Rig) -> Reply {
    let svc = rig.svc.clone();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(svc.run_command("run.avelino.slow".into(), "slow".into()));
    });
    rx
}

/// Run `slow` and return once its request is parked on the server.
fn in_flight(rig: &Rig) -> Reply {
    rig.loaded();
    let reply = run_slow(rig);
    rig.server
        .started
        .recv_timeout(RUN_BOUND)
        .expect("the plugin's request reached the server");
    reply
}

fn finish(rig: &Rig, reply: &Reply) -> Result<PluginRunDto, String> {
    rig.server.release.send(()).unwrap();
    reply.recv_timeout(RUN_BOUND).expect("the run answered")
}

#[test]
fn the_user_edits_while_a_plugin_waits_and_the_edit_survives() {
    let rig = Rig::new();
    let reply = in_flight(&rig);

    // The user types while the plugin is parked on the network.
    let host = rig.host.clone();
    let block = rig.user_block;
    let (edited_tx, edited) = mpsc::channel();
    std::thread::spawn(move || {
        let mut guard = host.workspace.lock();
        let ws = guard.as_mut().unwrap();
        outl_actions::block::edit_text(ws, &host.hlc, block, "typed while waiting").unwrap();
        let _ = edited_tx.send(());
    });
    edited
        .recv_timeout(USER_BOUND)
        .expect("the workspace lock is free while the plugin waits");

    let run = finish(&rig, &reply).expect("the run succeeds");
    assert_eq!(run.applied, 1, "errors: {:?}", run.errors);
    assert_eq!(
        rig.texts("log"),
        ["typed while waiting", "plugin says 200"],
        "the user's edit survives the plugin's apply"
    );

    // The edit made during the run still reaches `onOp`; the plugin's own
    // write does not.
    let swept = rig.svc.sync_hooks();
    assert_eq!(swept.applied, 1);
    assert_eq!(rig.texts("seen"), ["typed while waiting"]);
}

#[test]
fn a_workspace_swap_mid_run_applies_nothing() {
    let rig = Rig::new();
    let reply = in_flight(&rig);

    let other_dir = TempDir::new().unwrap();
    let other = open_at(other_dir.path(), ActorId::new());
    let old = rig
        .host
        .workspace
        .lock()
        .replace(other)
        .expect("a workspace was open");
    let old_ops = old.log().len();

    let err = finish(&rig, &reply).expect_err("the run is abandoned");
    assert!(err.contains("workspace changed"), "got: {err}");

    let guard = rig.host.workspace.lock();
    let now = guard.as_ref().unwrap();
    assert_eq!(now.log().len(), 0, "the new workspace was not written");
    assert!(outl_actions::page::find_by_slug(now, "log").is_none());
    assert_eq!(old.log().len(), old_ops, "nor was the one it came from");
}

#[test]
fn a_reload_mid_run_still_applies() {
    let rig = Rig::new();
    let reply = in_flight(&rig);

    // A peer reload keeps the root and replaces the tree.
    let fresh = replay_from_disk(rig.host.root.clone(), rig.host.hlc.clone()).unwrap();
    *rig.host.workspace.lock() = Some(fresh);

    let run = finish(&rig, &reply).expect("the run succeeds");
    assert_eq!(run.applied, 1, "errors: {:?}", run.errors);
    assert_eq!(rig.texts("log"), ["user", "plugin says 200"]);
}
