//! What a plugin run re-projects and what it leaves for undo.
//!
//! Only the pages the run touched are written; a page the user trashed while
//! the plugin ran is not brought back; and the undo step a run records never
//! reaches back past an edit the user made before the apply.

mod plugin_run_support;

use std::sync::mpsc;
use std::time::Duration;

use outl_tauri_shared::commands::history::undo_page;
use outl_tauri_shared::commands::plugin::{run, PluginRunReply};
use plugin_run_support::Rig;

const BOUND: Duration = Duration::from_secs(30);

/// `plugin_run` for `command`, on its own thread, with `page` on screen.
fn run_on(rig: &Rig, command: &str, page: outl_core::id::NodeId) -> mpsc::Receiver<PluginRunReply> {
    let host = rig.host.clone();
    let svc = rig.svc.clone();
    let command = command.to_string();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let reply = tauri::async_runtime::block_on(run(
            &*host,
            &svc,
            "run.avelino.slow".into(),
            command,
            Some(page.to_string()),
        ))
        .expect("plugin_run");
        let _ = tx.send(reply);
    });
    rx
}

#[test]
fn only_the_pages_a_run_touched_are_written() {
    let rig = Rig::new();
    rig.loaded();
    // Gone from disk, so a rewrite shows: the guarded writer recreates an
    // absent `.md`.
    let (log_md, two_md, one_md) = (
        rig.md_path(rig.log),
        rig.md_path(rig.two),
        rig.md_path(rig.one),
    );
    std::fs::remove_file(&log_md).unwrap();
    std::fs::remove_file(&two_md).unwrap();

    let run = rig
        .svc
        .run_command("run.avelino.slow".into(), "touch".into())
        .unwrap();

    assert_eq!(run.applied, 1, "errors: {:?}", run.errors);
    assert!(std::fs::read_to_string(&one_md)
        .unwrap()
        .contains("touched"));
    assert!(!log_md.exists(), "an untouched page was written");
    assert!(!two_md.exists(), "an untouched page was written");
}

#[test]
fn a_page_trashed_while_the_plugin_ran_is_not_resurrected() {
    let rig = Rig::new();
    rig.loaded();
    let log_md = rig.md_path(rig.log);
    let svc = rig.svc.clone();
    let (tx, reply) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(svc.run_command("run.avelino.slow".into(), "slow".into()));
    });
    rig.server.started.recv_timeout(BOUND).unwrap();

    // The user deletes the page the plugin is about to write to.
    {
        let mut guard = rig.host.workspace.lock();
        let ws = guard.as_mut().unwrap();
        let meta = outl_actions::page::delete(ws, &rig.host.hlc, "log").unwrap();
        outl_actions::remove_page_projection(&rig.host.root, &meta).unwrap();
    }
    assert!(!log_md.exists());

    rig.server.release.send(()).unwrap();
    let run = reply.recv_timeout(BOUND).unwrap().unwrap();

    assert_eq!(
        run.applied, 0,
        "the intent aimed at a deleted page is stale"
    );
    assert!(
        run.errors.iter().any(|e| e.contains("skipped")),
        "errors: {:?}",
        run.errors
    );
    assert!(!log_md.exists(), "the trashed page's `.md` came back");
}

#[test]
fn a_plugin_write_is_one_undo_step() {
    let rig = Rig::new();
    rig.loaded();
    let before = rig.render(rig.one);

    let reply = run_on(&rig, "touch", rig.one).recv_timeout(BOUND).unwrap();
    assert_eq!(reply.applied, 1, "errors: {:?}", reply.errors);
    assert_ne!(rig.render(rig.one), before);

    undo_page(&*rig.host, rig.one.to_string()).expect("a step was recorded");

    assert_eq!(rig.texts("one"), ["one block"]);
}

#[test]
fn the_undo_step_never_predates_an_edit_made_while_the_plugin_ran() {
    let rig = Rig::new();
    rig.loaded();
    let reply = run_on(&rig, "slow", rig.log);
    rig.server.started.recv_timeout(BOUND).unwrap();
    {
        let mut guard = rig.host.workspace.lock();
        let ws = guard.as_mut().unwrap();
        outl_actions::block::edit_text(ws, &rig.host.hlc, rig.user_block, "typed meanwhile")
            .unwrap();
    }
    rig.server.release.send(()).unwrap();
    let reply = reply.recv_timeout(BOUND).unwrap();
    assert_eq!(reply.applied, 1, "errors: {:?}", reply.errors);
    assert_eq!(rig.texts("log"), ["typed meanwhile", "plugin says 200"]);

    undo_page(&*rig.host, rig.log.to_string()).expect("a step was recorded");

    assert_eq!(
        rig.texts("log"),
        ["typed meanwhile"],
        "undo takes the plugin's block away and keeps the user's edit"
    );
}
