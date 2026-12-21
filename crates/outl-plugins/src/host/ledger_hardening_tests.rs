//! `ctx.writes`: what reviewers found in the first cut (API 1.2).
//!
//! A read-later sweep where one handler throws, and a ledger file the host
//! cannot read.

use serde_json::{json, Value};
use tempfile::TempDir;

use outl_actions::page::{self, PageKind};
use outl_core::hlc::HlcGenerator;
use outl_core::workspace::Workspace;

use super::ledger_tests::{
    apply, edit_step, entries, env, go, ledger_file, pend, seqs, stale_edit, ID,
};
use super::{PluginHost, ReadLaterVerdict};
use crate::capability::Capability;
use crate::host::tests::ws;
use crate::manifest::PluginManifest;
use crate::model::ReadLaterEvent;
use crate::permission::{Permission, PermissionSet};

const FIRST: &str = "run.x.first";
const SECOND: &str = "run.x.second";

const FIRST_JS: &str = r#"
globalThis.__outl_register({ activate(ctx) {
  ctx.capture.onReadLater(() => {
    ctx.writes.tag('r1');
    ctx.writes.ack(1);
    ctx.page.appendTree('inbox', [{ text: 'saved' }]);
    ctx.storage.set('pending', 'r1');
  });
}});
"#;

const THROWING_JS: &str = r#"
globalThis.__outl_register({ activate(ctx) {
  ctx.capture.onReadLater(() => { throw new Error('boom'); });
}});
"#;

fn load(host: &mut PluginHost, id: &str, js: &str) {
    let manifest = PluginManifest::parse(
        format!(
            r#"{{
            "id": "{id}", "name": "RL", "version": "1.0.0", "api": "^1.1", "main": "i.js",
            "capabilities": ["capture:read-later"],
            "permissions": ["read-page", "write-page", "submit-op", "storage:local"]
        }}"#
        )
        .as_bytes(),
    )
    .unwrap();
    let perms = PermissionSet::new(vec![
        Permission::ReadPage,
        Permission::WritePage,
        Permission::SubmitOp,
        Permission::StorageLocal,
    ]);
    host.load_plugin(manifest, js, perms, Value::Null).unwrap();
}

fn read_later_env(dir: &TempDir) -> (Workspace, HlcGenerator, PluginHost) {
    let (mut ws, hlc) = ws();
    page::open_or_create(&mut ws, &hlc, "inbox", "Inbox", PageKind::Page).unwrap();
    let mut host = PluginHost::new([Capability::CaptureReadLater].into_iter().collect());
    host.set_storage_dir(dir.path().to_path_buf());
    load(&mut host, FIRST, FIRST_JS);
    load(&mut host, SECOND, THROWING_JS);
    (ws, hlc, host)
}

#[test]
fn a_later_read_later_handler_that_throws_does_not_lose_the_report_of_an_earlier_one() {
    let dir = tempfile::tempdir().unwrap();
    // The first plugin has an old, handled report on file: its ack must
    // still commit, as its storage does.
    std::fs::create_dir_all(dir.path().join(FIRST)).unwrap();
    std::fs::write(
        dir.path().join(FIRST).join("writes.json"),
        json!({ "next_seq": 2, "entries": [{
            "seq": 1, "tag": "old", "kind": "edit-text", "block": "b",
            "reason": "stale", "message": "m"
        }]})
        .to_string(),
    )
    .unwrap();
    let (mut ws, hlc, mut host) = read_later_env(&dir);
    let snapshot = super::TurnSnapshot::capture(&ws);
    let pending = host
        .run_read_later_turn(snapshot, &ReadLaterEvent::default())
        .unwrap();

    let (verdict, _) = host.apply_read_later(&mut ws, &hlc, pending);

    assert_eq!(verdict, ReadLaterVerdict::Fallback);
    let file = std::fs::read(dir.path().join(FIRST).join("writes.json")).unwrap();
    let file: Value = serde_json::from_slice(&file).unwrap();
    let got = file["entries"].as_array().unwrap();
    assert_eq!(
        got.len(),
        1,
        "the old one is acked, the dropped write is not lost: {got:?}"
    );
    assert_eq!(got[0]["tag"], "r1");
    assert_eq!(got[0]["reason"], "abandoned");
    assert_eq!(got[0]["kind"], "append-tree");
    assert_eq!(got[0]["page"], "inbox");
    let storage = std::fs::read(dir.path().join(FIRST).join("storage.json")).unwrap();
    assert!(String::from_utf8_lossy(&storage).contains("r1"));
}

#[cfg(unix)]
mod unix {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn chmod(path: &std::path::Path, mode: u32) {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn a_ledger_file_that_cannot_be_read_right_now_is_never_overwritten() {
        let mut l = env();
        stale_edit(&mut l, "one");
        stale_edit(&mut l, "two");
        stale_edit(&mut l, "three");
        assert_eq!(seqs(l.dir.path()), vec![1, 2, 3]);
        let file = l.dir.path().join(ID).join("writes.json");
        // A new host over the same dir reads the file for the first time while
        // it is unreadable (a transient EACCES stands for EIO and EMFILE).
        l.host = super::super::ledger_tests::host_over(
            l.dir.path(),
            super::super::ledger_tests::perms(),
        );
        l.host.mark_synced(&l.ws);
        chmod(&file, 0o000);

        stale_edit(&mut l, "four");

        chmod(&file, 0o644);
        assert_eq!(
            seqs(l.dir.path()),
            vec![1, 2, 3],
            "the file on disk is untouched"
        );
        // Once it reads again, what was held is filed after what was there.
        go(&mut l, json!({ "read": true }));
        let got = entries(l.dir.path());
        let tags: Vec<_> = got.iter().map(|e| e["tag"].as_str().unwrap()).collect();
        assert_eq!(tags, vec!["one", "two", "three", "four"], "{got:?}");
    }

    #[test]
    fn a_ledger_that_could_not_be_saved_survives_the_plugin_being_loaded_again() {
        let mut l = env();
        stale_edit(&mut l, "one");
        let plugin_dir = l.dir.path().join(ID);
        chmod(&plugin_dir, 0o500);
        stale_edit(&mut l, "two");
        chmod(&plugin_dir, 0o755);
        assert_eq!(
            seqs(l.dir.path()),
            vec![1],
            "the second did not reach the file"
        );

        let js = "globalThis.__outl_register({ activate(ctx) {} });";
        super::load_ledger_plugin(&mut l.host, js);

        assert_eq!(seqs(l.dir.path()), vec![1, 2], "reloading wrote it out");
    }
}

fn load_ledger_plugin(host: &mut PluginHost, js: &str) {
    let manifest = PluginManifest::parse(
        format!(
            r#"{{
            "id": "{ID}", "name": "Ledger", "version": "1.0.0", "api": "^1.1", "main": "i.js",
            "capabilities": ["slash-command"],
            "permissions": ["read-page"]
        }}"#
        )
        .as_bytes(),
    )
    .unwrap();
    host.load_plugin(
        manifest,
        js,
        PermissionSet::new(vec![Permission::ReadPage]),
        Value::Null,
    )
    .unwrap();
}

#[test]
fn a_corrupt_ledger_file_is_kept_aside_not_erased() {
    let mut l = env();
    let file = l.dir.path().join(ID).join("writes.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"{ not json").unwrap();
    l.host = super::ledger_tests::host_over(l.dir.path(), super::ledger_tests::perms());
    l.host.mark_synced(&l.ws);

    stale_edit(&mut l, "after");

    assert_eq!(entries(l.dir.path()).len(), 1);
    let aside = std::fs::read(l.dir.path().join(ID).join("writes.json.bad")).unwrap();
    assert_eq!(aside, b"{ not json");
    assert!(ledger_file(l.dir.path()).is_some());
}

#[test]
fn an_ack_of_a_turn_that_saw_nothing_cannot_drop_what_another_turn_appended() {
    let mut l = env();
    let a = l.a;
    // Turn one is prepared while the ledger is empty, and acks far past it.
    let acker = pend(&mut l, json!({ "ack": 1_000_000 }));
    // Turn two lands a stale write first: seq 1.
    let writer = pend(
        &mut l,
        json!({ "tag": "w", "steps": [edit_step(a, "plugin")] }),
    );
    outl_actions::block::edit_text(&mut l.ws, &l.hlc, a, "user").unwrap();
    apply(&mut l, writer);
    assert_eq!(seqs(l.dir.path()), vec![1]);

    apply(&mut l, acker);

    assert_eq!(seqs(l.dir.path()), vec![1], "it never saw seq 1");
}
