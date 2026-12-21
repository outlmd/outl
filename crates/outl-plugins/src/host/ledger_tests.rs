//! `ctx.writes`: the ledger of writes the host did not land (API 1.2).
//!
//! The plugin below is driven by the arguments its command is given, so each
//! test says what the plugin did and what the user did after the snapshot.

use std::path::Path;

use serde_json::{json, Value};
use tempfile::TempDir;

use outl_actions::block;
use outl_actions::page::{self, PageKind};
use outl_core::hlc::HlcGenerator;
use outl_core::id::NodeId;
use outl_core::workspace::Workspace;

use super::{PendingTurn, PluginHost, PluginRun, TurnSnapshot};
use crate::capability::Capability;
use crate::host::tests::ws;
use crate::manifest::PluginManifest;
use crate::permission::{Permission, PermissionSet};

pub(super) const ID: &str = "run.x.ledger";
pub(super) const OTHER: &str = "run.x.quiet";

const JS: &str = r#"
globalThis.__outl_register({ activate(ctx) {
  ctx.commands.register('go', (args) => {
    const a = args || {};
    if ('tag' in a) ctx.writes.tag(a.tag);
    if (a.read) ctx.log.info('rejected ' + JSON.stringify(ctx.writes.rejected()));
    for (const s of a.steps || []) {
      switch (s.k) {
        case 'edit': ctx.blocks.edit(s.id, s.text); break;
        case 'tag': ctx.writes.tag(s.v); break;
        case 'raw': __outl_emit(JSON.stringify(s.v)); break;
        case 'tree': ctx.page.appendTree(s.slug, s.tree); break;
        case 'prop': ctx.blocks.setProp(s.id, s.key, s.value); break;
        case 'store': ctx.storage.set(s.key, s.value); break;
        case 'ack': ctx.writes.ack(s.v); break;
        case 'ackraw': ctx.writes.ack(eval(s.v)); break;
        case 'spam': for (let i = 0; i < s.n; i++) ctx.writes.rejected(); break;
        case 'rawspam': for (let i = 0; i < s.n; i++) __outl_emit('{"op":"edit-text"}'); break;
        case 'bigtag': ctx.writes.tag('x'.repeat(s.n)); break;
        case 'mutate': {
          const first = ctx.writes.rejected();
          first.length = 0;
          const second = ctx.writes.rejected();
          ctx.log.info('same ' + first.length + ' ' + second.length);
          break;
        }
        case 'throw': throw new Error('boom');
      }
    }
    if ('ack' in a) ctx.writes.ack(a.ack);
  });
  ctx.commands.register('plain', (args) => {
    for (const s of (args && args.steps) || []) {
      if (s.k === 'edit') ctx.blocks.edit(s.id, s.text);
    }
  });
  ctx.ops.onOp((op) => {
    if (op.kind === 'Edit' && op.text === 'boom') {
      ctx.writes.ack(1);
      throw new Error('hook boom');
    }
    if (op.kind === 'Edit' && op.text && op.text.startsWith('hook:')) {
      const parts = op.text.split(':');
      ctx.writes.tag(parts[1]);
      if (parts[2]) ctx.writes.ack(Number(parts[2]));
      ctx.blocks.edit(op.node, 'from-hook-' + parts[1]);
    }
  });
}});
"#;

/// Never touches `ctx.writes`, but writes through an op hook all the same.
const QUIET_JS: &str = r#"
globalThis.__outl_register({ activate(ctx) {
  ctx.ops.onOp((op) => {
    if (op.kind === 'Edit' && op.text && op.text.startsWith('hook:')) {
      ctx.blocks.edit(op.node, 'quiet-' + op.text);
    }
  });
}});
"#;

const CLIENT: &[Capability] = &[Capability::SlashCommand, Capability::OpHook];

pub(super) fn perms() -> Vec<Permission> {
    vec![
        Permission::ReadPage,
        Permission::WritePage,
        Permission::SubmitOp,
        Permission::ReadOpLog,
        Permission::StorageLocal,
    ]
}

fn load(host: &mut PluginHost, id: &str, js: &str, approved: Vec<Permission>) {
    let manifest = PluginManifest::parse(
        format!(
            r#"{{
            "id": "{id}", "name": "Ledger", "version": "1.0.0", "api": "^1.1", "main": "i.js",
            "capabilities": ["slash-command", "op-hook"],
            "permissions": ["read-page", "write-page", "submit-op", "read-op-log", "storage:local"],
            "contributes": {{ "commands": [{{ "id": "go", "title": "Go" }}] }}
        }}"#
        )
        .as_bytes(),
    )
    .unwrap();
    host.load_plugin(manifest, js, PermissionSet::new(approved), Value::Null)
        .unwrap();
}

/// A host over `dir` with the ledger plugin (and the quiet one) loaded.
pub(super) fn host_over(dir: &Path, approved: Vec<Permission>) -> PluginHost {
    let mut host = PluginHost::new(CLIENT.iter().copied().collect());
    host.set_storage_dir(dir.to_path_buf());
    load(&mut host, ID, JS, approved.clone());
    load(&mut host, OTHER, QUIET_JS, approved);
    host
}

pub(super) struct L {
    pub ws: Workspace,
    pub hlc: HlcGenerator,
    pub host: PluginHost,
    pub a: NodeId,
    pub b: NodeId,
    pub dir: TempDir,
}

pub(super) fn env_with(approved: Vec<Permission>) -> L {
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, hlc) = ws();
    let page = page::open_or_create(&mut ws, &hlc, "inbox", "Inbox", PageKind::Page).unwrap();
    let a = block::create_under(&mut ws, &hlc, page, Some("first")).unwrap();
    let b = block::create_under(&mut ws, &hlc, page, Some("second")).unwrap();
    let mut host = host_over(dir.path(), approved);
    host.mark_synced(&ws);
    L {
        ws,
        hlc,
        host,
        a,
        b,
        dir,
    }
}

pub(super) fn env() -> L {
    env_with(perms())
}

pub(super) fn pend_cmd(l: &mut L, command: &str, args: Value) -> PendingTurn {
    let snapshot = TurnSnapshot::capture(&l.ws);
    l.host
        .run_command_turn(snapshot, ID, command, Some(&args))
        .unwrap()
}

pub(super) fn pend(l: &mut L, args: Value) -> PendingTurn {
    pend_cmd(l, "go", args)
}

pub(super) fn apply(l: &mut L, p: PendingTurn) -> PluginRun {
    l.host.apply_turn(&mut l.ws, &l.hlc, p)
}

pub(super) fn go(l: &mut L, args: Value) -> PluginRun {
    let p = pend(l, args);
    apply(l, p)
}

pub(super) fn edit_step(id: NodeId, text: &str) -> Value {
    json!({ "k": "edit", "id": id.to_string(), "text": text })
}

/// One edit of `a` the user overrides before the apply: a `stale` entry.
pub(super) fn stale_edit(l: &mut L, tag: &str) -> PluginRun {
    let a = l.a;
    let p = pend(l, json!({ "tag": tag, "steps": [edit_step(a, "plugin")] }));
    // Not the text the snapshot saw, or the write would not be stale.
    block::edit_text(&mut l.ws, &l.hlc, a, &format!("user-{tag}")).unwrap();
    apply(l, p)
}

pub(super) fn ledger_file(dir: &Path) -> Option<Value> {
    let bytes = std::fs::read(dir.join(ID).join("writes.json")).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub(super) fn entries(dir: &Path) -> Vec<Value> {
    ledger_file(dir)
        .map(|f| f["entries"].as_array().cloned().unwrap_or_default())
        .unwrap_or_default()
}

pub(super) fn seqs(dir: &Path) -> Vec<u64> {
    entries(dir)
        .iter()
        .map(|e| e["seq"].as_u64().unwrap())
        .collect()
}

/// What `ctx.writes.rejected()` returned inside a `read: true` turn.
pub(super) fn seen_by_plugin(run: &PluginRun) -> Vec<Value> {
    let line = run
        .logs
        .iter()
        .find_map(|l| l.strip_prefix("rejected "))
        .unwrap_or_else(|| panic!("no rejected line in {:?}", run.logs));
    serde_json::from_str(line).unwrap()
}

// --- recorded: stale, denied, failed ------------------------------------------

#[test]
fn a_stale_edit_is_reported_with_its_tag_kind_and_block() {
    let mut l = env();
    let a = l.a;

    let run = stale_edit(&mut l, "run-1");

    assert_eq!(run.applied, 0);
    let got = entries(l.dir.path());
    assert_eq!(got.len(), 1, "entries: {got:?}");
    assert_eq!(got[0]["seq"], 1);
    assert_eq!(got[0]["tag"], "run-1");
    assert_eq!(got[0]["kind"], "edit-text");
    assert_eq!(got[0]["block"], a.to_string());
    assert_eq!(got[0]["reason"], "stale");
    assert!(got[0]["message"].as_str().unwrap().contains("changed"));

    let read = go(&mut l, json!({ "read": true }));
    assert_eq!(seen_by_plugin(&read), got, "the next turn sees the entry");
}

#[test]
fn a_denied_write_is_reported_as_denied() {
    let mut l = env_with(vec![Permission::ReadPage, Permission::StorageLocal]);
    let a = l.a;

    let run = go(&mut l, json!({ "tag": "t", "steps": [edit_step(a, "x")] }));

    assert_eq!(run.applied, 0);
    let got = entries(l.dir.path());
    assert_eq!(got.len(), 1, "entries: {got:?}");
    assert_eq!(got[0]["reason"], "denied");
    assert_eq!(got[0]["kind"], "edit-text");
    assert_eq!(got[0]["tag"], "t");
}

#[test]
fn an_action_error_is_reported_as_failed() {
    let mut l = env();

    go(
        &mut l,
        json!({ "tag": "t", "steps": [{ "k": "edit", "id": "not-an-id", "text": "x" }] }),
    );

    let got = entries(l.dir.path());
    assert_eq!(got.len(), 1, "entries: {got:?}");
    assert_eq!(got[0]["reason"], "failed");
    assert_eq!(got[0]["block"], "not-an-id");
}

#[test]
fn a_malformed_intent_is_reported_as_failed_in_its_place() {
    let mut l = env();
    let a = l.a;

    let run = go(
        &mut l,
        json!({ "tag": "m", "steps": [
            { "k": "raw", "v": { "op": "edit-text" } },
            edit_step(a, "good"),
            { "k": "raw", "v": { "op": "frobnicate" } },
        ]}),
    );

    assert_eq!(run.applied, 1, "the good intent still lands");
    let got = entries(l.dir.path());
    assert_eq!(got.len(), 2, "entries: {got:?}");
    assert_eq!(got[0]["kind"], "edit-text");
    assert_eq!(got[0]["reason"], "failed");
    assert_eq!(got[0]["tag"], "m");
    assert_eq!(got[1]["kind"], "unknown", "an op outside the ten kinds");
    assert_eq!(got[1]["reason"], "failed");
}

#[test]
fn an_append_tree_failure_reports_the_page_and_no_block() {
    let mut l = env();

    go(
        &mut l,
        json!({ "tag": "tree", "steps": [{ "k": "tree", "slug": "fresh",
            "tree": [{ "text": "x", "props": { "outl-backlinks-x": "1" } }] }] }),
    );

    let got = entries(l.dir.path());
    assert_eq!(got.len(), 1, "entries: {got:?}");
    assert_eq!(got[0]["kind"], "append-tree");
    assert_eq!(got[0]["page"], "fresh");
    assert_eq!(got[0]["tag"], "tree");
    assert!(got[0].get("block").is_none());
}

#[test]
fn a_prop_failure_reports_block_and_key() {
    let mut l = env();
    let a = l.a;

    go(
        &mut l,
        json!({ "read": true, "steps": [{ "k": "prop", "id": a.to_string(), "key": "outl-backlinks-x", "value": "1" }] }),
    );

    let got = entries(l.dir.path());
    assert_eq!(got.len(), 1, "entries: {got:?}");
    assert_eq!(got[0]["kind"], "set-prop");
    assert_eq!(got[0]["block"], a.to_string());
    assert_eq!(got[0]["key"], "outl-backlinks-x");
    assert_eq!(got[0]["tag"], Value::Null, "no tag was set");
}

#[test]
fn entries_come_in_intent_order_with_each_intents_own_tag() {
    let mut l = env();
    let (a, b) = (l.a, l.b);
    let p = pend(
        &mut l,
        json!({ "tag": "one", "steps": [
            edit_step(a, "p1"),
            { "k": "tag", "v": "two" },
            edit_step(b, "p2"),
            { "k": "tag", "v": null },
            { "k": "edit", "id": "bad", "text": "x" },
        ]}),
    );
    block::edit_text(&mut l.ws, &l.hlc, a, "u1").unwrap();
    block::edit_text(&mut l.ws, &l.hlc, b, "u2").unwrap();
    apply(&mut l, p);

    let got = entries(l.dir.path());
    let tags: Vec<_> = got.iter().map(|e| e["tag"].clone()).collect();
    assert_eq!(tags, vec![json!("one"), json!("two"), Value::Null]);
    assert_eq!(seqs(l.dir.path()), vec![1, 2, 3]);
}

#[test]
fn the_tag_resets_every_turn() {
    let mut l = env();
    stale_edit(&mut l, "first");

    let a = l.a;
    // Opted in by reading, not by tagging.
    let p = pend(
        &mut l,
        json!({ "read": true, "steps": [edit_step(a, "again")] }),
    );
    block::edit_text(&mut l.ws, &l.hlc, a, "user2").unwrap();
    apply(&mut l, p);

    let got = entries(l.dir.path());
    assert_eq!(got[0]["tag"], "first");
    assert_eq!(got[1]["tag"], Value::Null, "a new turn starts untagged");
}

// --- opt in --------------------------------------------------------------------

#[test]
fn a_plugin_that_ignores_the_api_gets_no_file_and_no_entries() {
    let mut l = env();
    let a = l.a;
    let p = pend_cmd(
        &mut l,
        "plain",
        json!({ "steps": [edit_step(a, "plugin")] }),
    );
    block::edit_text(&mut l.ws, &l.hlc, a, "user").unwrap();

    let run = apply(&mut l, p);

    assert_eq!(run.applied, 0, "the write was skipped as before");
    assert!(
        !l.dir.path().join(ID).join("writes.json").exists(),
        "no ledger file"
    );
}

#[test]
fn using_only_the_tag_is_enough_to_opt_in() {
    let mut l = env();
    let a = l.a;
    let p = pend(
        &mut l,
        json!({ "tag": "t", "steps": [edit_step(a, "plugin")] }),
    );
    block::edit_text(&mut l.ws, &l.hlc, a, "user").unwrap();
    apply(&mut l, p);
    assert_eq!(entries(l.dir.path()).len(), 1);
}

#[test]
fn a_turn_that_never_opted_in_records_nothing_even_with_a_ledger_on_disk() {
    let mut l = env();
    stale_edit(&mut l, "first");
    let a = l.a;
    let p = pend_cmd(&mut l, "plain", json!({ "steps": [edit_step(a, "p")] }));
    block::edit_text(&mut l.ws, &l.hlc, a, "user2").unwrap();
    apply(&mut l, p);
    assert_eq!(seqs(l.dir.path()), vec![1], "the quiet turn added nothing");
}

#[test]
fn the_file_is_written_only_when_it_changed() {
    let mut l = env();
    let a = l.a;

    // Opted in, everything lands, nothing to ack: no file at all.
    go(
        &mut l,
        json!({ "tag": "ok", "steps": [edit_step(a, "fine")] }),
    );
    assert!(ledger_file(l.dir.path()).is_none());

    // Same with an ack of an empty ledger.
    go(&mut l, json!({ "ack": 5 }));
    assert!(ledger_file(l.dir.path()).is_none());
}

#[test]
fn a_plugin_without_storage_permission_still_has_a_ledger() {
    let mut l = env_with(vec![
        Permission::ReadPage,
        Permission::WritePage,
        Permission::SubmitOp,
    ]);
    stale_edit(&mut l, "t");
    assert_eq!(entries(l.dir.path()).len(), 1);
}

#[test]
fn a_host_without_a_storage_dir_keeps_the_ledger_in_memory() {
    let (mut ws, hlc) = ws();
    let page = page::open_or_create(&mut ws, &hlc, "inbox", "Inbox", PageKind::Page).unwrap();
    let a = block::create_under(&mut ws, &hlc, page, Some("first")).unwrap();
    let mut host = PluginHost::new(CLIENT.iter().copied().collect());
    load(&mut host, ID, JS, perms());
    host.mark_synced(&ws);

    let snapshot = TurnSnapshot::capture(&ws);
    let p = host
        .run_command_turn(
            snapshot,
            ID,
            "go",
            Some(&json!({ "tag": "t", "steps": [edit_step(a, "p")] })),
        )
        .unwrap();
    block::edit_text(&mut ws, &hlc, a, "user").unwrap();
    host.apply_turn(&mut ws, &hlc, p);

    let snapshot = TurnSnapshot::capture(&ws);
    let p = host
        .run_command_turn(snapshot, ID, "go", Some(&json!({ "read": true })))
        .unwrap();
    let run = host.apply_turn(&mut ws, &hlc, p);
    assert_eq!(seen_by_plugin(&run).len(), 1);
}

// --- restart -------------------------------------------------------------------

#[test]
fn a_new_host_over_the_same_dir_still_sees_the_entry() {
    let mut l = env();
    stale_edit(&mut l, "before-restart");

    let mut again = host_over(l.dir.path(), perms());
    again.mark_synced(&l.ws);
    let snapshot = TurnSnapshot::capture(&l.ws);
    let p = again
        .run_command_turn(snapshot, ID, "go", Some(&json!({ "read": true })))
        .unwrap();
    let run = again.apply_turn(&mut l.ws, &l.hlc, p);

    let seen = seen_by_plugin(&run);
    assert_eq!(seen.len(), 1, "seen: {seen:?}");
    assert_eq!(seen[0]["tag"], "before-restart");
}

// --- abandon, throw ------------------------------------------------------------

#[test]
fn an_abandoned_run_reports_every_intent_as_abandoned() {
    let mut l = env();
    let (a, b) = (l.a, l.b);
    let p = pend(
        &mut l,
        json!({ "tag": "gone", "steps": [
            edit_step(a, "1"),
            edit_step(b, "2"),
            { "k": "tree", "slug": "fresh", "tree": [{ "text": "x" }] },
            { "k": "store", "key": "n", "value": 7 },
        ]}),
    );

    l.host.abandon_turn(p);

    let got = entries(l.dir.path());
    let kinds: Vec<_> = got.iter().map(|e| e["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, vec!["edit-text", "edit-text", "append-tree"]);
    assert!(got.iter().all(|e| e["reason"] == "abandoned"));
    assert!(got.iter().all(|e| e["tag"] == "gone"));
    assert_eq!(got[2]["page"], "fresh");
    let stored = std::fs::read(l.dir.path().join(ID).join("storage.json")).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&stored).unwrap(),
        json!({ "n": 7 }),
        "storage is kept on abandon, as before"
    );
}

#[test]
fn an_abandoned_run_of_a_plugin_that_never_opted_in_records_nothing() {
    let mut l = env();
    let a = l.a;
    let p = pend_cmd(&mut l, "plain", json!({ "steps": [edit_step(a, "x")] }));
    l.host.abandon_turn(p);
    assert!(!l.dir.path().join(ID).join("writes.json").exists());
}

#[test]
fn an_abandoned_run_commits_its_ack_like_its_storage() {
    let mut l = env();
    stale_edit(&mut l, "old");
    assert_eq!(seqs(l.dir.path()), vec![1]);

    let p = pend(&mut l, json!({ "ack": 1 }));
    l.host.abandon_turn(p);

    assert!(entries(l.dir.path()).is_empty(), "the ack went through");
}

#[test]
fn a_throwing_turn_records_nothing_and_acks_nothing() {
    let mut l = env();
    stale_edit(&mut l, "old");
    let a = l.a;
    let snapshot = TurnSnapshot::capture(&l.ws);
    let failed = l.host.run_command_turn(
        snapshot,
        ID,
        "go",
        Some(&json!({ "tag": "t", "steps": [
            edit_step(a, "p"), { "k": "ack", "v": 1 }, { "k": "throw" },
        ]})),
    );
    assert!(failed.is_err());

    assert_eq!(seqs(l.dir.path()), vec![1], "still there, never acked");
}

#[test]
fn a_hook_that_throws_in_a_sweep_acks_nothing() {
    // The throwing step is not collected, so neither its writes nor its ack
    // reach the ledger.
    let mut l = env();
    stale_edit(&mut l, "old");
    let a = l.a;
    l.host.mark_synced(&l.ws);
    block::edit_text(&mut l.ws, &l.hlc, a, "boom").unwrap();

    let sweep = l.host.snapshot_hooks(&l.ws).unwrap();
    let p = l.host.run_hooks_turn(sweep);
    let run = apply(&mut l, p);

    assert_eq!(run.errors.len(), 1, "errors: {:?}", run.errors);
    assert_eq!(seqs(l.dir.path()), vec![1]);
}
