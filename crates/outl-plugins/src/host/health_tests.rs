//! A plugin the host keeps stopping is paused, and the line it reads says where
//! it stands. Budgets are tens of milliseconds and never waited out.

use std::net::TcpListener;
use std::time::Duration;

use serde_json::{json, Value};

use outl_actions::block;
use outl_actions::page::{self, PageKind};
use outl_core::hlc::HlcGenerator;
use outl_core::id::NodeId;
use outl_core::workspace::Workspace;

use super::PluginHost;
use crate::capability::Capability;
use crate::health::{HealthStore, Outcome};
use crate::host::tests::ws;
use crate::limits::TurnKind;
use crate::manifest::PluginManifest;
use crate::permission::{Permission, PermissionSet};

const ID: &str = "run.x.health";
const SHORT: Duration = Duration::from_millis(40);

const JS: &str = r#"
globalThis.__outl_register({ activate(ctx) {
  ctx.commands.register('spin', () => { for (;;) ctx.config.get(); });
  ctx.commands.register('fine', () => { ctx.ui.notify('still here'); });
  ctx.commands.register('deep', () => { const f = () => f(); f(); });
  ctx.commands.register('boom', () => { __outl_test_panic(); });
  ctx.commands.register('fetch', (args) => {
    ctx.net.fetch('http://127.0.0.1:' + args.port + '/', { timeoutMs: 8000 });
    ctx.config.get(); // the first host call after the clock ran out
  });
  ctx.ops.onOp((op) => {
    if (op.kind === 'Edit' && (op.text || '').startsWith('spin')) { for (;;) ctx.config.get(); }
  });
}});
"#;

fn manifest() -> PluginManifest {
    PluginManifest::parse(
        format!(
            r#"{{
            "id": "{ID}", "name": "Health", "version": "1.0.0", "api": "^1.1", "main": "i.js",
            "capabilities": ["slash-command", "op-hook", "timer", "bootstrap"],
            "permissions": ["read-page", "network:127.0.0.1"],
            "contributes": {{
              "commands": [{{ "id": "fine", "title": "Fine" }}],
              "bootstrap": ["fine"],
              "timers": [{{ "command": "fine", "every": "5m" }}]
            }}
        }}"#
        )
        .as_bytes(),
    )
    .unwrap()
}

fn host_over(health: &HealthStore, command_budget: Duration) -> PluginHost {
    let mut host = PluginHost::new(
        [
            Capability::SlashCommand,
            Capability::OpHook,
            Capability::Timer,
            Capability::Bootstrap,
        ]
        .into_iter()
        .collect(),
    );
    host.set_health(health.clone());
    host.set_turn_budget(TurnKind::Command, command_budget);
    host.set_turn_budget(TurnKind::Hook, SHORT);
    host.load_plugin(
        manifest(),
        JS,
        PermissionSet::new(vec![
            Permission::ReadPage,
            Permission::Network(crate::permission::NetworkDomain::parse("127.0.0.1").unwrap()),
        ]),
        Value::Null,
    )
    .unwrap();
    host
}

struct E {
    ws: Workspace,
    hlc: HlcGenerator,
    host: PluginHost,
    health: HealthStore,
    a: NodeId,
}

fn env() -> E {
    let (mut ws, hlc) = ws();
    let page = page::open_or_create(&mut ws, &hlc, "inbox", "Inbox", PageKind::Page).unwrap();
    let a = block::create_under(&mut ws, &hlc, page, Some("first")).unwrap();
    let health = HealthStore::open(None);
    let mut host = host_over(&health, SHORT);
    host.mark_synced(&ws);
    E {
        ws,
        hlc,
        host,
        health,
        a,
    }
}

fn run(e: &mut E, command: &str) -> crate::host::PluginRun {
    e.host
        .run_command_with_args(&mut e.ws, &e.hlc, ID, command, None)
        .unwrap()
}

#[test]
fn three_stopped_commands_pause_the_plugin_and_each_line_says_where_it_stands() {
    let mut e = env();

    let first = run(&mut e, "spin").errors.remove(0);
    assert!(first.contains("Stopped 1 of 3 times in a row"), "{first}");
    let second = run(&mut e, "spin").errors.remove(0);
    assert!(second.contains("Stopped 2 of 3 times in a row"), "{second}");
    assert!(e.host.paused(ID).is_none());
    let third = run(&mut e, "spin").errors.remove(0);
    assert!(third.contains("so it is paused"), "{third}");
    assert!(third.contains("Settings"), "{third}");
    assert!(
        !third.contains("outl plugin resume"),
        "an app's record is not the one the CLI reads: {third}"
    );

    // Paused: the command does not even start. Had it run, the answer would be
    // the limit stop it hits, not the pause.
    let err = e
        .host
        .run_command(&mut e.ws, &e.hlc, ID, "spin")
        .unwrap_err()
        .to_string();
    assert!(err.contains("Health (run.x.health) is paused"), "{err}");
    let line = e.host.paused(ID).expect("paused");
    assert!(line.contains("paused"), "{line}");

    e.health.resume(ID).unwrap();
    assert_eq!(run(&mut e, "fine").notifications, vec!["still here"]);
}

#[test]
fn a_command_boa_ends_at_its_own_cap_counts_like_any_other_stop() {
    let mut e = env();
    for _ in 0..3 {
        run(&mut e, "deep");
    }
    assert!(e.host.paused(ID).is_some());
}

#[test]
fn a_clean_command_between_stops_of_the_same_kind_starts_the_count_over() {
    let mut e = env();
    run(&mut e, "spin");
    run(&mut e, "spin");
    assert_eq!(run(&mut e, "fine").notifications, vec!["still here"]);
    let line = run(&mut e, "spin").errors.remove(0);
    assert!(line.contains("Stopped 1 of 3"), "{line}");
    assert!(e.host.paused(ID).is_none());
}

#[test]
fn a_hook_that_keeps_being_stopped_is_paused_even_though_commands_work() {
    let mut e = env();
    for n in 1..=3 {
        // A command that works must not save it.
        assert_eq!(run_ok(&mut e), 1);
        block::edit_text(&mut e.ws, &e.hlc, e.a, &format!("spin {n}")).unwrap();
        let run = e.host.sync_hooks(&mut e.ws, &e.hlc).unwrap();
        assert!(!run.errors.is_empty(), "sweep {n} ran the hook");
    }
    assert!(e.host.paused(ID).is_some(), "three hook stops pause it");

    // From now on the hook is not dispatched: a dispatched spinner would be
    // stopped again and say so.
    block::edit_text(&mut e.ws, &e.hlc, e.a, "spin 4").unwrap();
    let run = e.host.sync_hooks(&mut e.ws, &e.hlc).unwrap();
    assert!(run.errors.is_empty(), "{:?}", run.errors);
}

fn run_ok(e: &mut E) -> usize {
    run(e, "fine").notifications.len()
}

#[test]
fn a_paused_plugin_runs_no_timer_and_no_bootstrap_even_after_it_was_scheduled() {
    let mut e = env();
    let t0 = std::time::Instant::now();
    assert!(e.host.due_timers(t0).is_empty());
    assert_eq!(e.host.bootstrap_commands().len(), 1);
    for _ in 0..3 {
        run(&mut e, "spin");
    }
    assert!(e.host.paused(ID).is_some());

    assert!(e.host.bootstrap_commands().is_empty());
    assert!(e.host.due_timers(t0 + Duration::from_secs(301)).is_empty());
}

#[test]
fn a_stop_spent_waiting_on_the_network_is_reported_and_never_counted() {
    // A server that accepts and never answers: only the clock ends the fetch.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let _held = std::thread::spawn(move || {
        let kept: Vec<_> = listener.incoming().take(8).collect();
        std::thread::sleep(Duration::from_secs(10));
        drop(kept);
    });
    let health = HealthStore::open(None);
    let (mut ws, hlc) = ws();
    let mut host = host_over(&health, Duration::from_millis(1000));
    host.mark_synced(&ws);

    for _ in 0..3 {
        let run = host
            .run_command_with_args(&mut ws, &hlc, ID, "fetch", Some(&json!({ "port": port })))
            .unwrap();
        let line = run.errors.first().expect("the stop is reported");
        assert!(line.contains("turn-time"), "{line}");
        assert!(line.contains("waiting on the network"), "{line}");
        assert!(!line.contains("in a row"), "no strike: {line}");
    }
    assert!(
        host.paused(ID).is_none(),
        "three network stops, still healthy"
    );
}

#[test]
fn a_fetch_that_fails_is_a_clean_turn_and_never_a_strike() {
    // Offline is not misbehaving: nobody listens on this port.
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let health = HealthStore::open(None);
    let (mut ws, hlc) = ws();
    let mut host = host_over(&health, Duration::from_secs(30));
    host.mark_synced(&ws);

    for _ in 0..5 {
        let run = host
            .run_command_with_args(&mut ws, &hlc, ID, "fetch", Some(&json!({ "port": port })))
            .unwrap();
        assert!(run.errors.is_empty(), "{:?}", run.errors);
    }

    assert!(host.paused(ID).is_none());
    let mut host = host_over(&health, SHORT);
    host.mark_synced(&ws);
    let line = host
        .run_command_with_args(&mut ws, &hlc, ID, "spin", None)
        .unwrap()
        .errors
        .remove(0);
    assert!(
        line.contains("Stopped 1 of 3"),
        "no strike was on the record: {line}"
    );
}

#[test]
fn a_panic_is_a_crash_strike_and_the_second_one_pauses_at_the_next_load() {
    let health = HealthStore::open(None);
    let (mut ws, hlc) = ws();

    let mut first = host_over(&health, SHORT);
    let err = first
        .run_command(&mut ws, &hlc, ID, "boom")
        .unwrap_err()
        .to_string();
    assert!(err.contains("crashed"), "{err}");
    assert!(health.is_paused(ID).is_none(), "one crash is a strike");

    // The next launch: the plugin loads again, and crashes again.
    let mut second = host_over(&health, SHORT);
    second.run_command(&mut ws, &hlc, ID, "boom").unwrap_err();
    assert!(health.is_paused(ID).is_some(), "two in a row pause it");
}

#[test]
fn a_clean_turn_clears_the_crash_before_a_second_one_can_pause() {
    let health = HealthStore::open(None);
    let (mut ws, hlc) = ws();
    let mut first = host_over(&health, SHORT);
    first.run_command(&mut ws, &hlc, ID, "boom").unwrap_err();
    let mut second = host_over(&health, SHORT);
    second.run_command(&mut ws, &hlc, ID, "fine").unwrap();
    let mut third = host_over(&health, SHORT);
    third.run_command(&mut ws, &hlc, ID, "boom").unwrap_err();
    assert!(health.is_paused(ID).is_none());
}

#[test]
fn a_host_with_no_record_never_pauses_anything() {
    let (mut ws, hlc) = ws();
    let mut host = PluginHost::new([Capability::SlashCommand].into_iter().collect());
    host.set_turn_budget(TurnKind::Command, SHORT);
    host.load_plugin(manifest(), JS, PermissionSet::new(vec![]), Value::Null)
        .unwrap();
    for _ in 0..5 {
        let run = host
            .run_command_with_args(&mut ws, &hlc, ID, "spin", None)
            .unwrap();
        assert!(!run.errors[0].contains("Stopped"), "{:?}", run.errors);
    }
    assert!(host.paused(ID).is_none());
    // And the record's own API is the only way in: nothing to resume.
    let _ = Outcome::Clean;
}
