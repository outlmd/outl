//! What the engine does when a turn runs out of budget, and when a plugin
//! calls the host from inside the host.
//!
//! Budgets are set to a few tens of milliseconds, never waited out, and every
//! test that could hang without its guard has a smaller bound of its own.

use std::net::TcpListener;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::*;
use crate::limits::{Limit, TurnKind};
use crate::model::ReadModel;
use crate::permission::{NetGrant, NetworkDomain};
use crate::runtime::PluginEngine;
use crate::secrets::MemorySecretStore;

/// A short budget: long enough for a plugin to start, short enough to be free.
const SHORT: Duration = Duration::from_millis(40);
/// A turn that should have been stopped by `SHORT` must be over well before this.
const BOUND: Duration = Duration::from_secs(5);

pub(super) fn engine(js: &str) -> BoaEngine {
    let mut e = BoaEngine::new().unwrap();
    e.load(js).unwrap();
    e
}

pub(super) fn run(e: &mut BoaEngine, command: &str) -> Result<TurnOutput, EngineError> {
    e.run_command(command, None, &ReadModel::default(), &Value::Null)
}

pub(super) fn hit_of(out: &TurnOutput) -> &LimitHit {
    out.limit_hit
        .as_ref()
        .unwrap_or_else(|| panic!("no limit hit; logs {:?}", out.logs))
}

#[test]
fn a_loop_of_host_calls_stops_at_the_budget_and_names_turn_time() {
    let mut e = engine(
        r#"globalThis.__outl_register({ activate(ctx) {
            ctx.commands.register('spin', () => { for (;;) ctx.config.get(); });
        }});"#,
    );
    e.set_turn_budget(TurnKind::Command, SHORT);

    let started = Instant::now();
    let out = run(&mut e, "spin").unwrap();

    assert!(started.elapsed() < BOUND);
    let hit = hit_of(&out);
    assert_eq!(hit.limit, Limit::TurnTime(TurnKind::Command));
    let line = hit.message("run.x.spin", "Spinner");
    assert!(line.contains("Spinner (run.x.spin)"), "{line}");
    assert!(line.contains("turn-time"), "{line}");
}

#[test]
fn each_host_call_checks_the_clock() {
    // One loop per native, so a native that forgot its `guard` runs its loop to
    // the end (bounded, so the failure is quick) and never reports a hit.
    let calls = [
        "ctx.config.get()",
        "ctx.log.info('x')",
        "ctx.ui.notify('x')",
        "ctx.ui.render('x')",
        "ctx.blocks.query({})",
        "ctx.blocks.edit('n', 'x')",
        "ctx.writes.tag('t')",
        "ctx.writes.rejected()",
        "ctx.writes.ack(1)",
        "ctx.storage.get('k')",
        "ctx.storage.set('k', 1)",
        "ctx.storage.delete('k')",
        "ctx.secrets.get('k')",
        "ctx.net.fetch('http://127.0.0.1:9/x', { timeoutMs: 50 })",
        "ctx.assets.readText('assets/' + '0'.repeat(64) + '.md')",
    ];
    for call in calls {
        let mut e = engine(&format!(
            r#"globalThis.__outl_register({{ activate(ctx) {{
                ctx.commands.register('spin', () => {{
                    for (let i = 0; i < 300000; i++) {{ try {{ {call}; }} catch (e) {{ if (String(e).startsWith('turn-time')) throw e; }} }}
                }});
            }}}});"#
        ));
        e.set_storage(true, serde_json::Map::new());
        e.set_secrets(true, "svc".into(), Some(Rc::new(MemorySecretStore::new())));
        e.set_assets_root(Some(std::env::temp_dir()));
        e.set_turn_budget(TurnKind::Command, SHORT);

        let started = Instant::now();
        let out = run(&mut e, "spin").unwrap();

        assert!(started.elapsed() < BOUND, "{call}");
        assert_eq!(
            hit_of(&out).limit,
            Limit::TurnTime(TurnKind::Command),
            "{call}"
        );
    }
}

#[test]
fn a_plugin_that_catches_the_stop_is_stopped_again_by_its_next_call() {
    let mut e = engine(
        r#"globalThis.__outl_register({ activate(ctx) {
            ctx.commands.register('stubborn', () => {
                try { for (;;) ctx.config.get(); } catch (e) { /* carry on */ }
                for (let i = 0; i < 5; i++) {
                    try { ctx.ui.notify('late ' + i); } catch (e) {}
                }
            });
        }});"#,
    );
    e.set_turn_budget(TurnKind::Command, SHORT);

    let out = run(&mut e, "stubborn").unwrap();

    assert!(hit_of(&out).limit == Limit::TurnTime(TurnKind::Command));
    assert!(out.notifications.is_empty(), "{:?}", out.notifications);
}

#[test]
fn the_stop_is_sticky_even_when_the_clock_has_not_run_out() {
    // A limit that is not the clock (the job cap) must also refuse every host
    // call that follows, not only the one that tripped it.
    let mut e = engine("globalThis.__outl_register({ activate(ctx) {} });");
    e.begin_turn(TurnKind::Command, &ReadModel::default(), &Value::Null);
    let mut shared = e.shared.borrow_mut();
    for _ in 0..=limits::MAX_JOBS_PER_TURN {
        let _ = shared.charge_job();
    }

    let first = shared.check().unwrap_err();
    assert_eq!(first.limit, Limit::Jobs);
    assert_eq!(shared.check().unwrap_err(), first);
}

#[test]
fn a_self_rescheduling_promise_stops_at_the_job_cap() {
    let mut e = engine(
        r#"globalThis.__outl_register({ activate(ctx) {
            ctx.commands.register('spin', () => {
                const again = () => Promise.resolve().then(again);
                again();
            });
        }});"#,
    );
    // No clock at all, so only the job counter can end it, however slow the
    // machine is. The cap is what makes this test finish.
    e.set_turn_budget(TurnKind::Command, Duration::MAX);

    let out = run(&mut e, "spin").unwrap();

    assert_eq!(hit_of(&out).limit, Limit::Jobs);
}

#[test]
fn a_promise_chain_that_spins_without_host_calls_is_cut_by_the_clock_between_jobs() {
    let mut e = engine(
        r#"globalThis.__outl_register({ activate(ctx) {
            ctx.commands.register('spin', () => {
                const again = () => Promise.resolve().then(again);
                again();
            });
        }});"#,
    );
    // Smaller than the time 100,000 jobs take, so the clock is what fires.
    e.set_turn_budget(TurnKind::Command, Duration::from_millis(1));

    let out = run(&mut e, "spin").unwrap();

    assert_eq!(
        hit_of(&out).limit,
        Limit::TurnTime(TurnKind::Command),
        "the job executor reads the clock too"
    );
}

#[test]
fn an_async_handler_still_runs_to_the_end() {
    let mut e = engine(
        r#"globalThis.__outl_register({ activate(ctx) {
            ctx.commands.register('go', async () => {
                await Promise.resolve();
                for (let i = 0; i < 50; i++) { await null; }
                ctx.ui.notify('done');
            });
        }});"#,
    );

    let out = run(&mut e, "go").unwrap();

    assert!(out.limit_hit.is_none());
    assert_eq!(out.notifications, vec!["done"]);
}

#[test]
fn a_hit_turn_hands_back_what_it_wrote_with_the_hit_on_it() {
    let mut e = engine(
        r#"globalThis.__outl_register({ activate(ctx) {
            ctx.commands.register('go', () => {
                ctx.blocks.edit('n1', 'before');
                for (;;) ctx.config.get();
            });
        }});"#,
    );
    e.set_turn_budget(TurnKind::Command, SHORT);

    let out = run(&mut e, "go").unwrap();

    assert_eq!(out.intents.len(), 1, "the host records it as abandoned");
    assert!(out.limit_hit.is_some());
}

#[test]
fn the_next_turn_starts_clean_after_a_hit() {
    let mut e = engine(
        r#"globalThis.__outl_register({ activate(ctx) {
            ctx.commands.register('spin', () => { for (;;) ctx.config.get(); });
            ctx.commands.register('ok', () => { ctx.ui.notify('fine'); });
        }});"#,
    );
    e.set_turn_budget(TurnKind::Command, SHORT);
    assert!(run(&mut e, "spin").unwrap().limit_hit.is_some());
    e.set_turn_budget(TurnKind::Command, BOUND);

    let out = run(&mut e, "ok").unwrap();

    assert!(out.limit_hit.is_none());
    assert_eq!(out.notifications, vec!["fine"]);
}

#[test]
fn activate_has_its_own_budget() {
    let mut e = BoaEngine::new().unwrap();
    e.set_turn_budget(TurnKind::Activate, SHORT);

    let err = e
        .load(r#"globalThis.__outl_register({ activate(ctx) { for (;;) ctx.config.get(); } });"#)
        .unwrap_err();

    match err {
        EngineError::Limit(hit) => assert_eq!(hit.limit, Limit::TurnTime(TurnKind::Activate)),
        other => panic!("expected a limit, got {other:?}"),
    }
}

#[test]
fn a_value_returning_turn_reports_a_hit_as_an_error() {
    let mut e = engine(
        r#"globalThis.__outl_register({ activate(ctx) {
            ctx.content.register('x', () => { for (;;) ctx.config.get(); });
        }});"#,
    );
    e.set_turn_budget(TurnKind::View, SHORT);

    let err = e.transform("x", "in", &Value::Null).unwrap_err();

    match err {
        EngineError::Limit(hit) => assert_eq!(hit.limit, Limit::TurnTime(TurnKind::View)),
        other => panic!("expected a limit, got {other:?}"),
    }
}

#[test]
fn a_fetch_is_cut_to_the_time_the_turn_has_left() {
    // A server that accepts and never answers, so only the clock ends the fetch.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let _held = std::thread::spawn(move || {
        let kept: Vec<_> = listener.incoming().take(1).collect();
        std::thread::sleep(Duration::from_secs(10));
        drop(kept);
    });
    let mut e = engine(&format!(
        r#"globalThis.__outl_register({{ activate(ctx) {{
            ctx.commands.register('slow', () => {{
                // Asks for far more than the turn has.
                ctx.net.fetch('http://127.0.0.1:{port}/', {{ timeoutMs: 8000 }});
                ctx.ui.notify('after');
            }});
        }}}});"#
    ));
    e.set_network(NetGrant {
        plugin_id: "run.x.slow".into(),
        domains: vec![NetworkDomain::parse("127.0.0.1").unwrap()],
    });
    e.set_turn_budget(TurnKind::Command, Duration::from_millis(300));

    let started = Instant::now();
    let out = run(&mut e, "slow").unwrap();

    assert!(
        started.elapsed() < Duration::from_secs(4),
        "the fetch ran {:?}",
        started.elapsed()
    );
    assert_eq!(hit_of(&out).limit, Limit::TurnTime(TurnKind::Command));
    assert!(out.notifications.is_empty(), "the turn was over");
}

#[test]
fn the_time_a_turn_waited_inside_fetch_is_reported_and_starts_over_each_turn() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let _held = std::thread::spawn(move || {
        let kept: Vec<_> = listener.incoming().take(1).collect();
        std::thread::sleep(Duration::from_secs(10));
        drop(kept);
    });
    let mut e = engine(&format!(
        r#"globalThis.__outl_register({{ activate(ctx) {{
            ctx.commands.register('slow', () => {{
                ctx.net.fetch('http://127.0.0.1:{port}/', {{ timeoutMs: 8000 }});
            }});
            ctx.commands.register('quick', () => {{ ctx.config.get(); }});
        }}}});"#
    ));
    e.set_network(NetGrant {
        plugin_id: "run.x.slow".into(),
        domains: vec![NetworkDomain::parse("127.0.0.1").unwrap()],
    });
    e.set_turn_budget(TurnKind::Command, Duration::from_millis(300));

    run(&mut e, "slow").unwrap();
    assert!(
        e.net_wait() >= Duration::from_millis(200),
        "{:?}",
        e.net_wait()
    );

    run(&mut e, "quick").unwrap();
    assert_eq!(e.net_wait(), Duration::ZERO, "the next turn starts at zero");
}

// --- a turn that overruns and then ends by itself -------------------------------

/// A pure-JS stretch of `ms` that makes no host call.
const SPIN_MS: &str = "const t0 = Date.now(); while (Date.now() - t0 < 120) {}";

#[test]
fn a_turn_that_overran_its_budget_and_then_returned_is_a_stop() {
    let mut e = engine(&format!(
        r#"globalThis.__outl_register({{ activate(ctx) {{
            ctx.commands.register('slow', () => {{ ctx.blocks.edit('n1', 'x'); {SPIN_MS} }});
            ctx.commands.register('ok', () => {{ ctx.ui.notify('fine'); }});
        }}}});"#
    ));
    e.set_turn_budget(TurnKind::Command, SHORT);

    let out = run(&mut e, "slow").unwrap();

    assert_eq!(
        hit_of(&out).limit,
        Limit::TurnTime(TurnKind::Command),
        "no host call came after the deadline, the end of the turn must look"
    );
    assert_eq!(
        out.intents.len(),
        1,
        "handed back so the host records it abandoned"
    );

    e.set_turn_budget(TurnKind::Command, BOUND);
    assert!(run(&mut e, "ok").unwrap().limit_hit.is_none());
}

#[test]
fn a_value_returning_turn_that_overran_is_an_error() {
    let mut e = engine(&format!(
        r#"globalThis.__outl_register({{ activate(ctx) {{
            ctx.content.register('x', () => {{ {SPIN_MS} return 'late'; }});
        }}}});"#
    ));
    e.set_turn_budget(TurnKind::View, SHORT);

    let err = e.transform("x", "in", &Value::Null).unwrap_err();

    assert!(matches!(err, EngineError::Limit(_)), "{err:?}");
}

// --- a turn that leaves jobs behind ---------------------------------------------

#[test]
fn a_job_left_by_a_turn_that_threw_does_not_run_in_the_next_turn() {
    let mut e = engine(
        r#"globalThis.__outl_register({ activate(ctx) {
            ctx.commands.register('leave', () => {
                Promise.resolve().then(() => ctx.ui.notify('leftover'));
                throw new Error('boom');
            });
            ctx.commands.register('ok', () => { ctx.ui.notify('fine'); });
        }});"#,
    );
    assert!(run(&mut e, "leave").is_err());

    let out = run(&mut e, "ok").unwrap();

    assert_eq!(
        out.notifications,
        vec!["fine"],
        "the old turn's job is gone"
    );
}

#[test]
fn a_job_left_by_a_page_view_does_not_run_in_the_next_turn() {
    let mut e = engine(
        r#"globalThis.__outl_register({ activate(ctx) {
            ctx.views.register('board', () => {
                Promise.resolve().then(() => ctx.ui.notify('leftover'));
                return '<p>x</p>';
            });
            ctx.commands.register('ok', () => { ctx.ui.notify('fine'); });
        }});"#,
    );
    e.render_page_view("board", &Value::Null, &ReadModel::default(), &Value::Null)
        .unwrap();

    let out = run(&mut e, "ok").unwrap();

    assert_eq!(out.notifications, vec!["fine"]);
}

// --- storage written at the deadline --------------------------------------------

#[test]
fn a_save_that_starts_just_past_the_deadline_is_written_whole() {
    // A fetch is cut to the time left, so a sync reaches its final save with
    // none left. Half a save is a store that disagrees with itself.
    let mut e = engine(&format!(
        r#"globalThis.__outl_register({{ activate(ctx) {{
            ctx.commands.register('save', () => {{
                {SPIN_MS}
                ctx.storage.set('token', 'new');
                ctx.storage.set('snapshot', 'new');
                ctx.storage.set('pending', 'new');
            }});
        }}}});"#
    ));
    e.set_storage(true, serde_json::Map::new());
    e.set_turn_budget(TurnKind::Command, SHORT);

    let out = run(&mut e, "save").unwrap();

    let kept = e.take_dirty_storage().expect("storage was written");
    assert_eq!(kept.len(), 3, "{kept:?}");
    assert_eq!(hit_of(&out).limit, Limit::TurnTime(TurnKind::Command));
}

#[test]
fn a_loop_of_storage_writes_is_still_stopped_after_the_grace() {
    let mut e = engine(
        r#"globalThis.__outl_register({ activate(ctx) {
            ctx.commands.register('spin', () => { for (;;) ctx.storage.set('k', 1); });
        }});"#,
    );
    e.set_storage(true, serde_json::Map::new());
    e.set_turn_budget(TurnKind::Command, SHORT);

    let started = Instant::now();
    let out = run(&mut e, "spin").unwrap();

    assert!(started.elapsed() < BOUND);
    assert_eq!(hit_of(&out).limit, Limit::TurnTime(TurnKind::Command));
}

// --- a host call that waits on the user -----------------------------------------

/// A keychain that waits, as one does behind an access prompt.
struct SlowStore;

impl SecretStore for SlowStore {
    fn get(&self, _: &str, _: &str) -> crate::error::Result<Option<String>> {
        std::thread::sleep(Duration::from_millis(120));
        Ok(Some("t".into()))
    }
    fn set(&self, _: &str, _: &str, _: &str) -> crate::error::Result<()> {
        Ok(())
    }
    fn delete(&self, _: &str, _: &str) -> crate::error::Result<()> {
        Ok(())
    }
}

#[test]
fn the_time_a_turn_waited_on_the_keychain_counts_as_waiting_on_the_host() {
    let mut e = engine(
        r#"globalThis.__outl_register({ activate(ctx) {
            ctx.commands.register('token', () => { ctx.secrets.get('t'); });
        }});"#,
    );
    e.set_secrets(true, "svc".into(), Some(Rc::new(SlowStore)));

    run(&mut e, "token").unwrap();

    assert!(
        e.net_wait() >= Duration::from_millis(100),
        "{:?}",
        e.net_wait()
    );
}

// --- a native called from inside a native ---------------------------------------

/// Calls `outer` with an argument whose `toString` calls the host again. That
/// is plugin code running while the outer native holds whatever it held.
fn reenter(outer: &str, extra_args: &str) -> String {
    format!(r#"{outer}({{ toString() {{ __outl_log('inner'); return 'k'; }} }}{extra_args});"#)
}

#[test]
fn a_native_whose_argument_calls_the_host_does_not_panic() {
    let natives = [
        reenter("__outl_log", ""),
        reenter("__outl_notify", ""),
        reenter("__outl_render", ""),
        reenter("__outl_storage_get", ""),
        reenter("__outl_storage_set", ", '1'"),
        // The value is the second argument, evaluated too.
        r#"__outl_storage_set('k', { toString() { __outl_log('inner'); return '1'; } });"#.into(),
        reenter("__outl_storage_delete", ""),
        reenter("__outl_secret_get", ""),
        reenter("__outl_read", ""),
        reenter("__outl_emit", ""),
    ];
    for call in natives {
        let mut e = engine(&format!(
            r#"globalThis.__outl_register({{ activate(ctx) {{
                ctx.commands.register('go', () => {{ {call} }});
            }}}});"#
        ));
        e.set_storage(true, serde_json::Map::new());
        e.set_secrets(true, "svc".into(), Some(Rc::new(MemorySecretStore::new())));

        let out = run(&mut e, "go");

        // Not a panic (the test would be dead) and not a stop: the inner call ran.
        let out = out.unwrap_or_else(|err| panic!("{call}: {err}"));
        assert!(out.limit_hit.is_none(), "{call}");
        assert!(
            out.logs.contains(&"inner".to_string()),
            "{call}: {:?}",
            out.logs
        );
    }
}
