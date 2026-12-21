//! The split turn and the `onOp` sweep: own ops, abandoned runs, storage.

use serde_json::{json, Value};

use outl_actions::block;

use super::turn_tests::{all_perms, apply, env, host, pend, text, Env, ID};
use super::{PluginRun, TurnSnapshot};
use crate::capability::Capability;
use crate::host::tests::ws;

fn sweep(e: &mut Env) -> PluginRun {
    e.host.sync_hooks(&mut e.ws, &e.hlc).unwrap()
}

#[test]
fn a_user_op_that_lands_during_the_run_still_reaches_on_op() {
    let mut e = env();
    let (a, b) = (e.a, e.b);
    let p = pend(
        &mut e,
        json!([{ "k": "edit", "id": b.to_string(), "text": "plugin" }]),
    );
    // The user types while the plugin waits.
    block::edit_text(&mut e.ws, &e.hlc, a, "typed meanwhile").unwrap();
    let run = apply(&mut e, p);
    assert_eq!(run.applied, 1, "errors: {:?}", run.errors);

    let swept = sweep(&mut e);

    assert_eq!(
        swept.logs,
        vec![format!("op Edit {a}")],
        "the user's edit is dispatched, the plugin's own is not"
    );
}

#[test]
fn the_plugins_own_ops_never_refire_its_hooks() {
    let mut e = env();
    let a = e.a;
    let p = pend(
        &mut e,
        json!([
            { "k": "edit", "id": a.to_string(), "text": "plugin" },
            { "k": "create", "parent": a.to_string(), "text": "kid" },
        ]),
    );
    apply(&mut e, p);

    assert!(sweep(&mut e).logs.is_empty());
    assert!(
        e.host.own_ops.is_empty(),
        "the sweep forgets what it passed"
    );
}

#[test]
fn a_hook_that_writes_does_not_loop_on_its_own_write() {
    let mut e = env();
    let a = e.a;
    block::edit_text(&mut e.ws, &e.hlc, a, "ping").unwrap();

    let first = sweep(&mut e);
    assert_eq!(first.applied, 1, "errors: {:?}", first.errors);
    assert_eq!(text(&e, a), "pong");

    assert!(sweep(&mut e).logs.is_empty(), "the pong is not dispatched");
}

#[test]
fn with_no_op_hook_plugin_the_sweep_ends_before_any_snapshot() {
    let mut e = env();
    e.host = host(&[Capability::SlashCommand], all_perms());
    let a = e.a;
    block::edit_text(&mut e.ws, &e.hlc, a, "typed").unwrap();

    assert!(e.host.snapshot_hooks(&e.ws).is_none());
    assert_eq!(e.host.last_seen, e.ws.log().len(), "the ops count as seen");
}

#[test]
fn a_sweep_of_only_the_plugins_own_ops_has_nothing_to_dispatch() {
    let mut e = env();
    let a = e.a;
    let p = pend(
        &mut e,
        json!([{ "k": "edit", "id": a.to_string(), "text": "plugin" }]),
    );
    apply(&mut e, p);
    assert!(e.host.snapshot_hooks(&e.ws).is_none());
    assert!(e.host.own_ops.is_empty());
}

#[test]
fn an_abandoned_sweep_is_dispatched_again_next_time() {
    let mut e = env();
    let a = e.a;
    block::edit_text(&mut e.ws, &e.hlc, a, "ping").unwrap();

    let first = e.host.snapshot_hooks(&e.ws).expect("one op to dispatch");
    let pending = e.host.run_hooks_turn(first);
    e.host.abandon_turn(pending);

    // Same op, same dispatch: nothing was consumed.
    let again = e.host.snapshot_hooks(&e.ws).expect("dispatched again");
    let pending = e.host.run_hooks_turn(again);
    let run = e.host.apply_turn(&mut e.ws, &e.hlc, pending);
    assert_eq!(run.logs, vec![format!("op Edit {a}")]);
    assert_eq!(text(&e, a), "pong");
    assert!(sweep(&mut e).logs.is_empty(), "applied: consumed for good");
}

#[test]
fn an_abandoned_sweep_whose_hook_threw_counts_as_consumed() {
    let mut e = env();
    let a = e.a;
    block::edit_text(&mut e.ws, &e.hlc, a, "bad").unwrap();

    let sweep_ = e.host.snapshot_hooks(&e.ws).unwrap();
    let pending = e.host.run_hooks_turn(sweep_);
    e.host.abandon_turn(pending);

    assert!(
        e.host.snapshot_hooks(&e.ws).is_none(),
        "a hook that always throws is not handed the same op forever"
    );
}

#[test]
fn a_hook_error_is_a_line_not_a_failure_and_the_sweep_still_ends() {
    let mut e = env();
    let a = e.a;
    block::edit_text(&mut e.ws, &e.hlc, a, "bad").unwrap();
    let run = sweep(&mut e);
    assert!(
        run.errors.iter().any(|l| l.starts_with(&format!("{ID}:"))),
        "errors: {:?}",
        run.errors
    );
    assert!(sweep(&mut e).logs.is_empty());
}

// --- ctx.storage ---------------------------------------------------------------

fn storage_env() -> (Env, tempfile::TempDir) {
    let mut e = env();
    let dir = tempfile::tempdir().unwrap();
    e.host.set_storage_dir(dir.path().to_path_buf());
    (e, dir)
}

fn stored(dir: &tempfile::TempDir) -> Option<Value> {
    let bytes = std::fs::read(dir.path().join(ID).join("storage.json")).ok()?;
    serde_json::from_slice(&bytes).ok()
}

#[test]
fn storage_writes_land_only_once_the_turn_is_applied() {
    let (mut e, dir) = storage_env();
    let p = pend(&mut e, json!([{ "k": "store", "key": "n", "value": 7 }]));
    assert!(stored(&dir).is_none(), "nothing on disk before the apply");

    apply(&mut e, p);

    assert_eq!(stored(&dir), Some(json!({ "n": 7 })));
}

#[test]
fn an_abandoned_run_still_persists_its_storage_writes() {
    // The JS already ran and may have made HTTP writes it records in
    // `ctx.storage`; only the intents are dropped, which are what would
    // address the wrong workspace.
    let (mut e, dir) = storage_env();
    let p = pend(&mut e, json!([{ "k": "store", "key": "n", "value": 7 }]));

    e.host.abandon_turn(p);

    assert_eq!(stored(&dir), Some(json!({ "n": 7 })));
}

#[test]
fn a_handler_that_throws_still_persists_what_it_wrote() {
    let (mut e, dir) = storage_env();
    let snapshot = TurnSnapshot::capture(&e.ws);
    let steps = json!({ "steps": [
        { "k": "store", "key": "cursor", "value": 3 },
        { "k": "throw" },
    ]});
    let failed = e.host.run_command_turn(snapshot, ID, "go", Some(&steps));

    assert!(failed.is_err());
    assert_eq!(stored(&dir), Some(json!({ "cursor": 3 })));
}

#[test]
fn a_hook_that_throws_after_writing_storage_still_persists_it() {
    // Before the split an engine error skipped `finish_turn` and the write
    // was lost; the next `prepare_turn` would have overwritten it.
    let (mut e, dir) = storage_env();
    let a = e.a;
    block::edit_text(&mut e.ws, &e.hlc, a, "badstore").unwrap();

    let run = sweep(&mut e);

    assert_eq!(run.errors.len(), 1, "errors: {:?}", run.errors);
    assert_eq!(stored(&dir), Some(json!({ "seen": a.to_string() })));
}

#[test]
fn later_ops_of_one_sweep_see_the_storage_writes_of_earlier_ones() {
    let (mut e, dir) = storage_env();
    let (a, b) = (e.a, e.b);
    block::edit_text(&mut e.ws, &e.hlc, a, "count").unwrap();
    block::edit_text(&mut e.ws, &e.hlc, b, "count").unwrap();

    let run = sweep(&mut e);

    assert!(run.errors.is_empty(), "errors: {:?}", run.errors);
    assert_eq!(stored(&dir), Some(json!({ "n": 2 })), "both ops counted");
}

#[test]
fn a_snapshot_carries_the_workspace_root_for_the_client_to_compare() {
    // The root a client compares before applying: in-memory has none, a
    // workspace on disk has its own.
    let (w, _) = ws();
    assert!(TurnSnapshot::capture(&w).root().is_none());
    let mut e = env();
    let p = pend(&mut e, json!([]));
    assert!(p.root().is_none());
    e.host.abandon_turn(p);
}

#[test]
fn read_later_with_no_handler_falls_back_and_applies_nothing() {
    let mut e = env();
    let snapshot = TurnSnapshot::capture(&e.ws);
    let event = crate::model::ReadLaterEvent::default();
    let pending = e.host.run_read_later_turn(snapshot, &event).unwrap();
    let before = e.ws.log().len();
    let (verdict, run) = e.host.apply_read_later(&mut e.ws, &e.hlc, pending);
    assert_eq!(verdict, crate::host::ReadLaterVerdict::Fallback);
    assert_eq!(run.applied, 0);
    assert_eq!(e.ws.log().len(), before);
}

#[test]
fn the_full_pipeline_wrappers_still_work_end_to_end() {
    let mut e = env();
    let a = e.a;
    let run = e
        .host
        .run_command_with_args(
            &mut e.ws,
            &e.hlc,
            ID,
            "go",
            Some(&json!({ "steps": [{ "k": "edit", "id": a.to_string(), "text": "wrapped" }] })),
        )
        .unwrap();
    assert_eq!(run.applied, 1);
    assert_eq!(text(&e, a), "wrapped");
}
