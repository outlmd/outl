//! Boa's own caps (loop iterations, nested calls) end a turn like the host's.

use serde_json::Value;

use super::limits_tests::{engine, hit_of, run};
use super::*;
use crate::limits::Limit;
use crate::runtime::PluginEngine;

/// Boa's own caps, small enough that reaching them is free.
fn with_small_loops(js: &str) -> BoaEngine {
    let mut e = engine(js);
    e.context
        .runtime_limits_mut()
        .set_loop_iteration_limit(1_000);
    e
}

#[test]
fn an_endless_loop_is_a_stop_even_when_the_plugin_tries_to_catch_it() {
    for body in [
        "() => { while (true) {} }",
        "() => { try { while (true) {} } catch (e) {} }",
        "async () => { while (true) {} }",
        "() => { ctx.ui.notify({ toString() { while (true) {} } }); }",
    ] {
        let mut e = with_small_loops(&format!(
            "globalThis.__outl_register({{ activate(ctx) {{
                ctx.commands.register('spin', {body});
                ctx.commands.register('fine', () => {{ ctx.ui.notify('ok'); }});
            }}}});"
        ));

        let out = run(&mut e, "spin").unwrap_or_else(|err| panic!("{body}: {err}"));
        let limit = out.limit_hit.as_ref().map(|hit| hit.limit);
        assert_eq!(limit, Some(Limit::LoopIterations), "{body}");

        let next = run(&mut e, "fine").unwrap();
        assert!(next.limit_hit.is_none(), "{body}");
        assert_eq!(next.notifications, vec!["ok"], "{body}");
    }
}

/// Boa drops the error when it ends an async function that already awaited, so
/// this loop ends but is not counted. When this fails, Boa reports it: move the
/// case to the test above and drop the note in `limits.rs`.
#[test]
fn an_endless_loop_after_an_await_ends_but_is_not_seen() {
    let mut e = with_small_loops(
        "globalThis.__outl_register({ activate(ctx) {
            ctx.commands.register('spin', async () => { await null; while (true) {} });
            ctx.commands.register('fine', () => { ctx.ui.notify('ok'); });
        }});",
    );
    assert!(run(&mut e, "spin").unwrap().limit_hit.is_none());
    assert_eq!(run(&mut e, "fine").unwrap().notifications, vec!["ok"]);
}

#[test]
fn endless_recursion_is_a_stop() {
    let mut e = engine(
        "globalThis.__outl_register({ activate(ctx) {
            ctx.commands.register('deep', () => { const f = () => f(); f(); });
        }});",
    );
    let out = run(&mut e, "deep").unwrap();
    assert_eq!(hit_of(&out).limit, Limit::Recursion);
}

#[test]
fn an_endless_loop_in_a_turn_that_returns_a_value_is_a_limit_error() {
    let mut e = with_small_loops(
        "globalThis.__outl_register({ activate(ctx) {
            ctx.content.register('x', () => { while (true) {} });
        }});",
    );
    let err = e.transform("x", "in", &Value::Null).unwrap_err();
    assert!(
        matches!(&err, EngineError::Limit(hit) if hit.limit == Limit::LoopIterations),
        "{err:?}"
    );
}

#[test]
fn an_error_the_plugin_throws_is_not_a_stop() {
    let mut e = engine(
        "globalThis.__outl_register({ activate(ctx) {
            ctx.commands.register('bad', () => { throw new RangeError('RuntimeLimitError: no'); });
        }});",
    );
    assert!(matches!(run(&mut e, "bad"), Err(EngineError::Script(_))));
}
