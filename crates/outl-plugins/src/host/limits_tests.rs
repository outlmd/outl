//! A turn that reaches a limit, seen from the host: nothing it asked for is
//! applied, what it stored is kept, every write is reported as abandoned, and
//! one plugin's crash leaves the others running.
//!
//! Budgets are tens of milliseconds and are set per test, never waited out.

use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};

use outl_actions::block;
use outl_actions::page::{self, PageKind};
use outl_core::hlc::HlcGenerator;
use outl_core::id::NodeId;
use outl_core::workspace::Workspace;

use super::ledger_tests::{entries, ID};
use super::{PluginHost, TurnSnapshot};
use crate::capability::Capability;
use crate::host::tests::ws;
use crate::limits::TurnKind;
use crate::manifest::PluginManifest;
use crate::permission::{Permission, PermissionSet};

const SHORT: Duration = Duration::from_millis(40);

const JS: &str = r#"
globalThis.__outl_register({ activate(ctx) {
  ctx.commands.register('go', (args) => {
    ctx.writes.tag('t');
    ctx.blocks.edit(args.id, 'plugin');
    ctx.storage.set('k', 1);
    if (args.spin) { for (;;) ctx.config.get(); }
  });
  ctx.commands.register('boom', () => { __outl_test_panic(); });
  // Past its budget with no host call after: the clock has to be read at the end.
  ctx.commands.register('late', (args) => {
    ctx.writes.tag('t');
    ctx.blocks.edit(args.id, 'plugin');
    const t0 = Date.now();
    while (Date.now() - t0 < 120) {}
  });
  ctx.commands.register('fine', () => { ctx.ui.notify('still here'); });
  ctx.content.register('x', () => { for (;;) ctx.config.get(); });
  ctx.ops.onOp((op) => {
    if (op.kind === 'Edit' && op.text === 'spin') { for (;;) ctx.config.get(); }
  });
}});
"#;

const SPIN_ON_ACTIVATE: &str = r#"
globalThis.__outl_register({ activate(ctx) { for (;;) ctx.config.get(); } });
"#;

fn manifest(id: &str) -> PluginManifest {
    PluginManifest::parse(
        format!(
            r#"{{
            "id": "{id}", "name": "Limits", "version": "1.0.0", "api": "^1.1", "main": "i.js",
            "capabilities": ["slash-command", "op-hook"],
            "permissions": ["read-page", "write-page", "submit-op", "read-op-log", "storage:local"],
            "contributes": {{ "commands": [{{ "id": "go", "title": "Go" }}] }}
        }}"#
        )
        .as_bytes(),
    )
    .unwrap()
}

fn perms() -> PermissionSet {
    PermissionSet::new(vec![
        Permission::ReadPage,
        Permission::WritePage,
        Permission::SubmitOp,
        Permission::ReadOpLog,
        Permission::StorageLocal,
    ])
}

fn load(host: &mut PluginHost, id: &str, js: &str) -> crate::error::Result<()> {
    host.load_plugin(manifest(id), js, perms(), Value::Null)
}

struct E {
    ws: Workspace,
    hlc: HlcGenerator,
    host: PluginHost,
    a: NodeId,
    dir: tempfile::TempDir,
}

fn env() -> E {
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, hlc) = ws();
    let page = page::open_or_create(&mut ws, &hlc, "inbox", "Inbox", PageKind::Page).unwrap();
    let a = block::create_under(&mut ws, &hlc, page, Some("first")).unwrap();
    let mut host = PluginHost::new(
        [Capability::SlashCommand, Capability::OpHook]
            .into_iter()
            .collect(),
    );
    host.set_storage_dir(dir.path().to_path_buf());
    host.set_turn_budget(TurnKind::Command, SHORT);
    host.set_turn_budget(TurnKind::Hook, SHORT);
    host.set_turn_budget(TurnKind::View, SHORT);
    load(&mut host, ID, JS).unwrap();
    host.mark_synced(&ws);
    E {
        ws,
        hlc,
        host,
        a,
        dir,
    }
}

fn text_of(e: &E, id: NodeId) -> String {
    e.ws.block_text(id).unwrap()
}

fn stored(dir: &Path) -> Value {
    let bytes = std::fs::read(dir.join(ID).join("storage.json")).expect("storage.json");
    serde_json::from_slice(&bytes).unwrap()
}

fn spin_args(e: &E) -> Value {
    json!({ "id": e.a.to_string(), "spin": true })
}

#[test]
fn a_turn_over_its_budget_applies_nothing_keeps_storage_and_reports_every_write_abandoned() {
    let mut e = env();
    let args = spin_args(&e);

    let snapshot = TurnSnapshot::capture(&e.ws);
    let pending = e
        .host
        .run_command_turn(snapshot, ID, "go", Some(&args))
        .unwrap();
    let run = e.host.apply_turn(&mut e.ws, &e.hlc, pending);

    assert_eq!(run.applied, 0);
    assert_eq!(text_of(&e, e.a), "first", "the edit was not applied");
    assert_eq!(run.errors.len(), 1, "{:?}", run.errors);
    let line = &run.errors[0];
    assert!(line.contains(&format!("Limits ({ID})")), "{line}");
    assert!(line.contains("turn-time"), "{line}");
    assert!(line.contains("nothing was written"), "{line}");
    assert_eq!(stored(e.dir.path())["k"], 1, "storage stays as written");
    let got = entries(e.dir.path());
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0]["reason"], "abandoned");
    assert_eq!(got[0]["tag"], "t");
    assert!(
        got[0]["message"].as_str().unwrap().contains("turn-time"),
        "{got:?}"
    );
}

#[test]
fn a_turn_that_ends_by_itself_after_its_budget_applies_nothing_to_a_user_who_moved_on() {
    // The caller was told it stopped responding and went on editing. When the
    // turn finally returns, none of what it wrote may land.
    let mut e = env();
    let args = json!({ "id": e.a.to_string() });

    let snapshot = TurnSnapshot::capture(&e.ws);
    let pending = e
        .host
        .run_command_turn(snapshot, ID, "late", Some(&args))
        .unwrap();
    let run = e.host.apply_turn(&mut e.ws, &e.hlc, pending);

    assert_eq!(run.applied, 0);
    assert_eq!(text_of(&e, e.a), "first");
    assert!(run.errors[0].contains("turn-time"), "{:?}", run.errors);
    let got = entries(e.dir.path());
    assert_eq!(got[0]["reason"], "abandoned", "{got:?}");
}

#[test]
fn a_turn_over_its_budget_that_is_abandoned_reports_the_limit_in_the_ledger() {
    let mut e = env();
    let args = spin_args(&e);

    let snapshot = TurnSnapshot::capture(&e.ws);
    let pending = e
        .host
        .run_command_turn(snapshot, ID, "go", Some(&args))
        .unwrap();
    e.host.abandon_turn(pending);

    let got = entries(e.dir.path());
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0]["reason"], "abandoned");
    assert!(
        got[0]["message"].as_str().unwrap().contains("turn-time"),
        "the cause, not the generic text: {got:?}"
    );
    assert_eq!(stored(e.dir.path())["k"], 1);
}

#[test]
fn a_hook_over_its_budget_consumes_its_ops_even_when_the_run_is_abandoned() {
    let mut e = env();
    block::edit_text(&mut e.ws, &e.hlc, e.a, "spin").unwrap();

    let sweep = e.host.snapshot_hooks(&e.ws).expect("an op to dispatch");
    let pending = e.host.run_hooks_turn(sweep);
    e.host.abandon_turn(pending);

    assert!(
        e.host.snapshot_hooks(&e.ws).is_none(),
        "a hook that always hits its limit must not be handed the same op forever"
    );
}

const COUNTING_SPIN: &str = r#"
globalThis.__outl_register({ activate(ctx) {
  ctx.ops.onOp(() => {
    ctx.storage.set('seen', (ctx.storage.get('seen') || 0) + 1);
    for (;;) ctx.config.get();
  });
}});
"#;

const COUNTING_PANIC: &str = r#"
globalThis.__outl_register({ activate(ctx) {
  ctx.ops.onOp(() => {
    ctx.storage.set('seen', (ctx.storage.get('seen') || 0) + 1);
    __outl_test_panic();
  });
}});
"#;

/// More blocks edited, so a sweep has several ops to hand out.
fn edit_four_blocks(e: &mut E) {
    let page = page::open_or_create(&mut e.ws, &e.hlc, "inbox", "Inbox", PageKind::Page).unwrap();
    for text in ["one", "two", "three"] {
        let id = block::create_under(&mut e.ws, &e.hlc, page, Some("x")).unwrap();
        block::edit_text(&mut e.ws, &e.hlc, id, text).unwrap();
    }
    block::edit_text(&mut e.ws, &e.hlc, e.a, "four").unwrap();
}

fn seen(e: &E, id: &str) -> Value {
    let bytes = std::fs::read(e.dir.path().join(id).join("storage.json")).expect("storage.json");
    serde_json::from_slice::<Value>(&bytes).unwrap()["seen"].clone()
}

#[test]
fn a_plugin_stopped_in_a_sweep_is_not_fed_the_ops_that_follow() {
    // Each op it was fed would cost a whole budget on the one plugin thread.
    let mut e = env();
    let id = "run.x.counter";
    load(&mut e.host, id, COUNTING_SPIN).unwrap();
    e.host.mark_synced(&e.ws);
    edit_four_blocks(&mut e);

    let sweep = e.host.snapshot_hooks(&e.ws).expect("ops to dispatch");
    let pending = e.host.run_hooks_turn(sweep);
    e.host.abandon_turn(pending);

    assert_eq!(seen(&e, id), 1, "it was stopped by the first op it got");
}

#[test]
fn a_plugin_that_crashed_in_a_sweep_is_told_once_not_once_per_op() {
    let mut e = env();
    let id = "run.x.crasher";
    load(&mut e.host, id, COUNTING_PANIC).unwrap();
    e.host.mark_synced(&e.ws);
    edit_four_blocks(&mut e);

    let sweep = e.host.snapshot_hooks(&e.ws).expect("ops to dispatch");
    let pending = e.host.run_hooks_turn(sweep);
    let run = e.host.apply_turn(&mut e.ws, &e.hlc, pending);

    assert_eq!(
        run.errors.len(),
        1,
        "{:?}: one line for the crash, none for the ops after it",
        run.errors
    );
}

#[test]
fn a_plugin_that_spins_in_activate_does_not_load_and_the_error_names_it() {
    let mut host = PluginHost::new([Capability::SlashCommand].into_iter().collect());
    host.set_turn_budget(TurnKind::Activate, SHORT);

    let started = std::time::Instant::now();
    let err = load(&mut host, ID, SPIN_ON_ACTIVATE)
        .unwrap_err()
        .to_string();

    assert!(err.contains(&format!("Limits ({ID})")), "{err}");
    assert!(err.contains("turn-time"), "{err}");
    // The default `activate` budget is 15 s: finishing far sooner proves the
    // host's budget reached the engine.
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_transformer_over_its_budget_is_an_error_that_names_the_plugin() {
    let mut e = env();

    let err = e
        .host
        .transform_block(ID, "x", "input")
        .unwrap_err()
        .to_string();

    assert!(err.contains(&format!("Limits ({ID})")), "{err}");
    assert!(err.contains("turn-time"), "{err}");
}

#[test]
fn one_plugins_panic_leaves_the_others_running_and_it_stays_off() {
    let mut e = env();
    let other = "run.x.fine";
    load(&mut e.host, other, JS).unwrap();
    e.host.mark_synced(&e.ws);

    let first = e
        .host
        .run_command(&mut e.ws, &e.hlc, ID, "boom")
        .unwrap_err()
        .to_string();
    assert!(first.contains(&format!("Limits ({ID})")), "{first}");
    assert!(first.contains("crashed"), "{first}");
    assert!(first.contains("injected native panic"), "{first}");

    let run = e
        .host
        .run_command(&mut e.ws, &e.hlc, other, "fine")
        .unwrap();
    assert_eq!(run.notifications, vec!["still here"]);

    // Not restarted: the engine is gone, and the answer says so again.
    let again = e
        .host
        .run_command(&mut e.ws, &e.hlc, ID, "fine")
        .unwrap_err()
        .to_string();
    assert!(again.contains("crashed"), "{again}");
    // Everything else the host asks of it still answers.
    assert!(!e.host.has_read_later_handler());
    let run = e.host.sync_hooks(&mut e.ws, &e.hlc).unwrap();
    assert!(run.errors.is_empty());
}

/// The host publishes each turn of a plugin it loaded to the watch it was
/// given, under the plugin's name and id. A second thread reads the watch while
/// the turn spins on the clock.
#[test]
fn a_watched_host_publishes_the_running_turn_with_the_plugin_name() {
    use crate::watch::TurnWatch;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    let e = env();
    let watch = TurnWatch::new();
    let mut host = PluginHost::new([Capability::SlashCommand].into_iter().collect());
    host.set_turn_watch(watch.clone());
    host.set_turn_budget(TurnKind::Command, Duration::from_millis(300));
    load(&mut host, ID, JS).unwrap();
    let args = spin_args(&e);

    let done = Arc::new(AtomicBool::new(false));
    let reader = {
        let (watch, done) = (watch.clone(), done.clone());
        std::thread::spawn(move || {
            let give_up = std::time::Instant::now() + Duration::from_secs(10);
            while std::time::Instant::now() < give_up && !done.load(Ordering::Acquire) {
                if let Some(r) = watch.running() {
                    return Some(r);
                }
                std::thread::yield_now();
            }
            None
        })
    };
    let snapshot = TurnSnapshot::capture(&e.ws);
    let _ = host.run_command_turn(snapshot, ID, "go", Some(&args));
    done.store(true, Ordering::Release);

    let seen = reader
        .join()
        .unwrap()
        .expect("the turn was visible while it ran");
    assert_eq!(seen.plugin, format!("Limits ({ID})"));
    assert_eq!(seen.kind, TurnKind::Command);
    assert_eq!(seen.budget, Duration::from_millis(300));
    assert_eq!(watch.running(), None, "and gone once it ended");
}
