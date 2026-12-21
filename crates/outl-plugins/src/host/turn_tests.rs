//! The split turn: stale intents, batched durability, touched pages.
//!
//! The plugin below is driven by the `steps` its command is given, so each
//! test says what the plugin did and what the user did *after* the snapshot,
//! which is the whole point of the split.

use serde_json::{json, Value};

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

pub(super) const ID: &str = "run.x.turn";

const JS: &str = r#"
globalThis.__outl_register({ activate(ctx) {
  ctx.commands.register('go', (args) => {
    for (const s of (args && args.steps) || []) {
      switch (s.k) {
        case 'edit': ctx.blocks.edit(s.id, s.text); break;
        case 'toggle': ctx.blocks.toggleTodo(s.id); break;
        case 'delete': ctx.blocks.delete(s.id); break;
        case 'move': ctx.blocks.move(s.id, s.target); break;
        case 'prop': ctx.blocks.setProp(s.id, s.key, s.value); break;
        case 'create': ctx.blocks.create(s.parent, s.text); break;
        case 'tree': ctx.page.appendTree(s.slug, s.tree); break;
        case 'after': ctx.blocks.createAfter(s.id, s.text); break;
        case 'subtree': ctx.blocks.appendTree(s.parent, s.tree); break;
        case 'ensure': ctx.page.create(s.slug); break;
        case 'store': ctx.storage.set(s.key, s.value); break;
        case 'throw': throw new Error('boom');
      }
    }
  });
  ctx.ops.onOp((op) => {
    ctx.log.info('op ' + op.kind + ' ' + op.node);
    if (op.kind === 'Edit' && op.text === 'ping') ctx.blocks.edit(op.node, 'pong');
    if (op.kind === 'Edit' && op.text === 'bad') throw new Error('hook boom');
    if (op.kind === 'Edit' && op.text === 'badstore') {
      ctx.storage.set('seen', op.node);
      throw new Error('hook boom');
    }
    if (op.kind === 'Edit' && op.text === 'count') {
      ctx.storage.set('n', (ctx.storage.get('n') || 0) + 1);
    }
  });
}});
"#;

pub(super) fn host(client: &[Capability], perms: Vec<Permission>) -> PluginHost {
    let mut host = PluginHost::new(client.iter().copied().collect());
    let manifest = PluginManifest::parse(
        format!(
            r#"{{
            "id": "{ID}", "name": "Turn", "version": "1.0.0", "api": "^1.1", "main": "i.js",
            "capabilities": ["slash-command", "op-hook"],
            "permissions": ["read-page", "write-page", "submit-op", "read-op-log", "storage:local"],
            "contributes": {{ "commands": [{{ "id": "go", "title": "Go" }}] }}
        }}"#
        )
        .as_bytes(),
    )
    .unwrap();
    host.load_plugin(manifest, JS, PermissionSet::new(perms), Value::Null)
        .unwrap();
    host
}

pub(super) fn all_perms() -> Vec<Permission> {
    vec![
        Permission::ReadPage,
        Permission::WritePage,
        Permission::SubmitOp,
        Permission::ReadOpLog,
        Permission::StorageLocal,
    ]
}

pub(super) const BOTH: &[Capability] = &[Capability::SlashCommand, Capability::OpHook];

/// A workspace with page `inbox` holding blocks `a` ("first") and `b`
/// ("second"), and a synced host.
pub(super) struct Env {
    pub ws: Workspace,
    pub hlc: HlcGenerator,
    pub host: PluginHost,
    pub page: NodeId,
    pub a: NodeId,
    pub b: NodeId,
}

pub(super) fn env() -> Env {
    let (mut ws, hlc) = ws();
    let page = page::open_or_create(&mut ws, &hlc, "inbox", "Inbox", PageKind::Page).unwrap();
    let a = block::create_under(&mut ws, &hlc, page, Some("first")).unwrap();
    let b = block::create_under(&mut ws, &hlc, page, Some("second")).unwrap();
    let mut host = host(BOTH, all_perms());
    host.mark_synced(&ws);
    Env {
        ws,
        hlc,
        host,
        page,
        a,
        b,
    }
}

/// Snapshot, then run the `go` command with these steps. The workspace is
/// free again afterwards, as it is for a client's plugin thread.
pub(super) fn pend(e: &mut Env, steps: Value) -> PendingTurn {
    let snapshot = TurnSnapshot::capture(&e.ws);
    e.host
        .run_command_turn(snapshot, ID, "go", Some(&json!({ "steps": steps })))
        .unwrap()
}

pub(super) fn apply(e: &mut Env, pending: PendingTurn) -> PluginRun {
    e.host.apply_turn(&mut e.ws, &e.hlc, pending)
}

pub(super) fn text(e: &Env, id: NodeId) -> String {
    e.ws.block_text(id).unwrap()
}

fn skipped(run: &PluginRun, kind: &str) -> bool {
    run.errors
        .iter()
        .any(|l| l.starts_with(&format!("{ID}: skipped `{kind}`")))
}

// --- stale intents ----------------------------------------------------------

#[test]
fn a_block_the_user_edited_during_the_run_keeps_the_users_text() {
    let mut e = env();
    let a = e.a;
    let p = pend(
        &mut e,
        json!([{ "k": "edit", "id": a.to_string(), "text": "plugin" }]),
    );
    block::edit_text(&mut e.ws, &e.hlc, a, "user").unwrap();

    let run = apply(&mut e, p);

    assert_eq!(run.applied, 0, "a skipped intent is not counted");
    assert_eq!(run.errors.len(), 1, "errors: {:?}", run.errors);
    assert!(skipped(&run, "edit-text"), "errors: {:?}", run.errors);
    assert_eq!(text(&e, a), "user");
}

#[test]
fn an_edit_is_not_skipped_when_the_user_already_typed_what_the_plugin_wants() {
    let mut e = env();
    let a = e.a;
    let p = pend(
        &mut e,
        json!([{ "k": "edit", "id": a.to_string(), "text": "same" }]),
    );
    block::edit_text(&mut e.ws, &e.hlc, a, "same").unwrap();

    let run = apply(&mut e, p);

    assert!(run.errors.is_empty(), "errors: {:?}", run.errors);
    assert_eq!(run.applied, 1);
    assert_eq!(text(&e, a), "same");
}

#[test]
fn a_toggle_is_skipped_when_the_user_changed_the_todo_state() {
    let mut e = env();
    let a = e.a;
    let p = pend(&mut e, json!([{ "k": "toggle", "id": a.to_string() }]));
    block::toggle_todo(&mut e.ws, &e.hlc, a).unwrap();
    assert_eq!(text(&e, a), "TODO first");

    let run = apply(&mut e, p);

    assert_eq!(run.applied, 0);
    assert!(skipped(&run, "toggle-todo"), "errors: {:?}", run.errors);
    assert_eq!(text(&e, a), "TODO first", "the user's toggle stands");
}

#[test]
fn a_toggle_and_an_edit_of_one_block_both_apply() {
    // Each intent is judged against the workspace as the user left it, not as
    // the plugin's own earlier intents left it: the toggle must not make the
    // edit look like a conflict.
    let mut e = env();
    let a = e.a;
    let p = pend(
        &mut e,
        json!([
            { "k": "toggle", "id": a.to_string() },
            { "k": "edit", "id": a.to_string(), "text": "DONE edited" },
        ]),
    );
    let run = apply(&mut e, p);

    assert_eq!(run.applied, 2, "errors: {:?}", run.errors);
    assert!(run.errors.is_empty());
    assert_eq!(text(&e, a), "DONE edited");
}

/// Delete `a` as a plugin would, after the user did `user` to the workspace.
fn delete_after(user: impl FnOnce(&mut Env)) -> (Env, PluginRun) {
    let mut e = env();
    let a = e.a;
    // `a` gets a child so "its children changed" has something to compare.
    block::create_under(&mut e.ws, &e.hlc, a, Some("child")).unwrap();
    let p = pend(&mut e, json!([{ "k": "delete", "id": a.to_string() }]));
    user(&mut e);
    let run = apply(&mut e, p);
    (e, run)
}

fn is_trashed(e: &Env, id: NodeId) -> bool {
    e.ws.tree().parent(id) == Some(NodeId::trash())
}

#[test]
fn a_delete_goes_through_when_nothing_about_the_block_changed() {
    let (e, run) = delete_after(|e| {
        let b = e.b;
        block::edit_text(&mut e.ws, &e.hlc, b, "elsewhere").unwrap();
    });
    assert_eq!(run.applied, 1, "errors: {:?}", run.errors);
    assert!(is_trashed(&e, e.a));
}

#[test]
fn a_delete_is_skipped_when_the_text_changed() {
    let (e, run) = delete_after(|e| {
        let a = e.a;
        block::edit_text(&mut e.ws, &e.hlc, a, "kept").unwrap();
    });
    assert!(skipped(&run, "delete"), "errors: {:?}", run.errors);
    assert!(!is_trashed(&e, e.a));
}

#[test]
fn a_delete_is_skipped_when_a_child_was_added() {
    // `delete` trashes the whole subtree, so a new child is new content.
    let (e, run) = delete_after(|e| {
        let a = e.a;
        block::create_under(&mut e.ws, &e.hlc, a, Some("new child")).unwrap();
    });
    assert!(skipped(&run, "delete"), "errors: {:?}", run.errors);
    assert!(!is_trashed(&e, e.a));
}

#[test]
fn a_delete_is_skipped_when_a_child_was_removed() {
    let (e, run) = delete_after(|e| {
        let a = e.a;
        let kids = outl_actions::tree::children_of(&e.ws, a);
        block::delete(&mut e.ws, &e.hlc, kids[0].0).unwrap();
    });
    assert!(skipped(&run, "delete"), "errors: {:?}", run.errors);
    assert!(!is_trashed(&e, e.a));
}

#[test]
fn a_delete_is_skipped_when_the_block_moved_under_another_parent() {
    let (e, run) = delete_after(|e| {
        let (a, b) = (e.a, e.b);
        block::move_under(&mut e.ws, &e.hlc, a, b).unwrap();
    });
    assert!(skipped(&run, "delete"), "errors: {:?}", run.errors);
    assert!(!is_trashed(&e, e.a));
}

#[test]
fn an_intent_on_a_block_the_user_deleted_is_skipped_not_an_action_error() {
    let mut e = env();
    let a = e.a;
    let p = pend(
        &mut e,
        json!([{ "k": "edit", "id": a.to_string(), "text": "late" }]),
    );
    block::delete(&mut e.ws, &e.hlc, a).unwrap();

    let run = apply(&mut e, p);

    assert_eq!(run.applied, 0);
    assert!(skipped(&run, "edit-text"), "errors: {:?}", run.errors);
    assert_eq!(text(&e, a), "first", "the trashed block was not rewritten");
}

#[test]
fn a_move_is_skipped_when_the_user_moved_the_block_first() {
    let mut e = env();
    let (a, b) = (e.a, e.b);
    let p = pend(
        &mut e,
        json!([{ "k": "move", "id": a.to_string(), "target": { "toPage": "archive" } }]),
    );
    block::move_under(&mut e.ws, &e.hlc, a, b).unwrap();

    let run = apply(&mut e, p);

    assert_eq!(run.applied, 0);
    assert!(skipped(&run, "move"), "errors: {:?}", run.errors);
    assert_eq!(e.ws.tree().parent(a), Some(b), "the user's move stands");
    assert!(
        page::find_by_slug(&e.ws, "archive").is_none(),
        "a skipped move must not create its destination page"
    );
}

#[test]
fn a_move_still_applies_when_only_the_text_changed() {
    let mut e = env();
    let a = e.a;
    let p = pend(
        &mut e,
        json!([{ "k": "move", "id": a.to_string(), "target": { "toPage": "archive" } }]),
    );
    block::edit_text(&mut e.ws, &e.hlc, a, "reworded").unwrap();

    let run = apply(&mut e, p);

    assert_eq!(run.applied, 1, "errors: {:?}", run.errors);
    assert_eq!(text(&e, a), "reworded");
}

#[test]
fn a_prop_write_is_skipped_only_when_that_key_changed() {
    let mut e = env();
    let a = e.a;
    page::set_property(
        &mut e.ws,
        &e.hlc,
        a,
        "status",
        Some(outl_core::property::PropValue::Text("open".into())),
    )
    .unwrap();
    let p = pend(
        &mut e,
        json!([
            { "k": "prop", "id": a.to_string(), "key": "status", "value": "done" },
            { "k": "prop", "id": a.to_string(), "key": "owner", "value": "me" },
        ]),
    );
    // The user changes `status` and leaves `owner` alone.
    page::set_property(
        &mut e.ws,
        &e.hlc,
        a,
        "status",
        Some(outl_core::property::PropValue::Text("blocked".into())),
    )
    .unwrap();

    let run = apply(&mut e, p);

    assert_eq!(run.applied, 1, "errors: {:?}", run.errors);
    assert!(skipped(&run, "set-prop"), "errors: {:?}", run.errors);
    let value = |k: &str| page::read_text_prop(&e.ws, a, k);
    assert_eq!(value("status").as_deref(), Some("blocked"));
    assert_eq!(value("owner").as_deref(), Some("me"));
}

#[test]
fn a_page_the_plugin_saw_and_the_user_deleted_is_not_resurrected() {
    let mut e = env();
    page::open_or_create(&mut e.ws, &e.hlc, "archive", "Archive", PageKind::Page).unwrap();
    let p = pend(
        &mut e,
        json!([{ "k": "tree", "slug": "archive", "tree": [{ "text": "late" }] }]),
    );
    page::delete(&mut e.ws, &e.hlc, "archive").unwrap();

    let run = apply(&mut e, p);

    assert_eq!(run.applied, 0);
    assert!(skipped(&run, "append-tree"), "errors: {:?}", run.errors);
    assert!(page::find_by_slug(&e.ws, "archive").is_none());
}

#[test]
fn a_page_that_did_not_exist_at_the_snapshot_is_created_as_before() {
    let mut e = env();
    let p = pend(
        &mut e,
        json!([{ "k": "tree", "slug": "fresh", "tree": [{ "text": "hello" }] }]),
    );
    // Someone else made the same page meanwhile: still no conflict.
    page::open_or_create(&mut e.ws, &e.hlc, "fresh", "Fresh", PageKind::Page).unwrap();

    let run = apply(&mut e, p);

    assert_eq!(run.applied, 1, "errors: {:?}", run.errors);
}

#[test]
fn creating_under_a_block_the_user_edited_is_not_a_conflict() {
    let mut e = env();
    let a = e.a;
    let p = pend(
        &mut e,
        json!([{ "k": "create", "parent": a.to_string(), "text": "note" }]),
    );
    block::edit_text(&mut e.ws, &e.hlc, a, "user text").unwrap();

    let run = apply(&mut e, p);

    assert_eq!(run.applied, 1, "errors: {:?}", run.errors);
    assert_eq!(outl_actions::tree::children_of(&e.ws, a).len(), 1);
}

#[test]
fn a_denied_intent_is_reported_and_not_applied() {
    let mut e = env();
    e.host = host(BOTH, vec![Permission::ReadPage]);
    let a = e.a;
    let p = pend(
        &mut e,
        json!([{ "k": "edit", "id": a.to_string(), "text": "x" }]),
    );
    let run = apply(&mut e, p);
    assert_eq!(run.applied, 0);
    assert!(
        run.errors[0].starts_with(&format!("{ID}: denied `write-page`")),
        "errors: {:?}",
        run.errors
    );
}

#[test]
fn creating_under_a_block_the_user_deleted_is_skipped_and_leaves_no_junk() {
    let mut e = env();
    let a = e.a;
    let p = pend(
        &mut e,
        json!([{ "k": "create", "parent": a.to_string(), "text": "note" }]),
    );
    block::delete(&mut e.ws, &e.hlc, a).unwrap();
    let ops = e.ws.log().len();

    let run = apply(&mut e, p);

    assert_eq!(run.applied, 0);
    assert!(skipped(&run, "create-under"), "errors: {:?}", run.errors);
    assert_eq!(
        e.ws.log().len(),
        ops,
        "no op written under a trashed parent"
    );
}

#[test]
fn every_way_of_landing_on_a_block_the_user_deleted_is_skipped() {
    let cases = [
        ("after", "create-after"),
        ("subtree", "append-tree"),
        ("move", "move"),
    ];
    for (step, kind) in cases {
        let mut e = env();
        let (a, b) = (e.a.to_string(), e.b.to_string());
        let step = match step {
            "after" => json!({ "k": "after", "id": a, "text": "note" }),
            "subtree" => json!({ "k": "subtree", "parent": a, "tree": [{ "text": "note" }] }),
            _ => json!({ "k": "move", "id": b, "target": { "toParent": a } }),
        };
        let p = pend(&mut e, json!([step]));
        let gone = e.a;
        block::delete(&mut e.ws, &e.hlc, gone).unwrap();
        let ops = e.ws.log().len();

        let run = apply(&mut e, p);

        assert_eq!(run.applied, 0, "{kind}");
        assert!(skipped(&run, kind), "{kind}: {:?}", run.errors);
        assert_eq!(e.ws.log().len(), ops, "{kind} wrote junk ops");
    }
}
