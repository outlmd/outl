//! `ctx.writes` natives: the engine's half of the rejected-write ledger.
//!
//! Calling any of the three opts the turn in to the ledger (`writes_used`).
//! Nothing here throws or trusts its input: a plugin that misuses them only
//! loses its own reports, it never reaches the host.

use std::cell::RefCell;
use std::rc::Rc;

use boa_engine::{js_string, Context, JsValue, NativeFunction};

use crate::model::{clip, MAX_LEDGER_FIELD_CHARS};
use crate::runtime::EngineError;

use super::{arg_string, guard, reg, EngineShared};

/// Register `__outl_writes_tag`, `__outl_writes_rejected` and
/// `__outl_writes_ack` (the prelude wraps them as `ctx.writes`).
pub(super) fn register(
    context: &mut Context,
    shared: &Rc<RefCell<EngineShared>>,
) -> Result<(), EngineError> {
    // __outl_writes_tag(labelJson), __outl_writes_rejected() and
    // __outl_writes_ack(n): `ctx.writes`. Calling any of them opts the turn in
    // to the rejected-write ledger. Nothing here throws or trusts its input:
    // a plugin that misuses them only loses its own reports.
    let tag_shared = shared.clone();
    let tag_fn = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            guard(&tag_shared)?;
            let label: Option<String> =
                serde_json::from_str(&arg_string(args, ctx)).unwrap_or(None);
            let mut s = tag_shared.borrow_mut();
            s.write_tag = label.map(|l| clip(&l, MAX_LEDGER_FIELD_CHARS));
            s.out.writes_used = true;
            Ok(JsValue::undefined())
        })
    };
    reg(context, "__outl_writes_tag", 1, tag_fn)?;

    let rejected_shared = shared.clone();
    let rejected_fn = unsafe {
        NativeFunction::from_closure(move |_, _args, _ctx| {
            guard(&rejected_shared)?;
            let mut s = rejected_shared.borrow_mut();
            s.out.writes_used = true;
            // The list is stable within a turn, so the prelude keeps what the
            // first call returned. Copying a big ledger into JS on every call
            // would let a plugin that loops on `rejected()` cost the whole host.
            if s.rejected_reads > 0 {
                return Ok(JsValue::undefined());
            }
            s.rejected_reads += 1;
            let json = if s.rejected.is_empty() {
                "[]".to_string()
            } else {
                s.rejected.to_string()
            };
            Ok(JsValue::from(js_string!(json)))
        })
    };
    reg(context, "__outl_writes_rejected", 0, rejected_fn)?;

    let ack_shared = shared.clone();
    let ack_fn = unsafe {
        NativeFunction::from_closure(move |_, args, ctx| {
            guard(&ack_shared)?;
            let raw = arg_string(args, ctx);
            let mut s = ack_shared.borrow_mut();
            s.out.writes_used = true;
            match parse_ack(&raw) {
                Some(n) => s.out.ack = Some(s.out.ack.map_or(n, |old| old.max(n))),
                None => s.out.logs.push(format!(
                    "ctx.writes.ack ignored: `{}` is not a sequence number",
                    clip(&raw, 40)
                )),
            }
            Ok(JsValue::undefined())
        })
    };
    reg(context, "__outl_writes_ack", 1, ack_fn)?;

    Ok(())
}

/// A `ctx.writes.ack` argument as a sequence number: a finite number of at
/// least 1, cut to a whole number. `NaN`, infinities, zero, negatives and
/// anything that is not a number are `None`; a huge one saturates, and the
/// host clamps it to what the turn could see.
fn parse_ack(raw: &str) -> Option<u64> {
    let n: f64 = raw.trim().parse().ok()?;
    (n.is_finite() && n >= 1.0).then(|| n.floor() as u64)
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::super::BoaEngine;
    use super::*;
    use crate::model::ReadModel;
    use crate::runtime::PluginEngine;

    const WRITER: &str = r#"
        globalThis.__outl_register({ activate(ctx) {
            ctx.commands.register('go', (a) => {
                if (a && 'tag' in a) ctx.writes.tag(a.tag);
                ctx.blocks.edit('n1', 'x');
                ctx.writes.tag('later');
                ctx.blocks.edit('n2', 'y');
                ctx.log.info(JSON.stringify(ctx.writes.rejected()));
                ctx.log.info(JSON.stringify(ctx.writes.rejected()));
            });
            ctx.commands.register('quiet', () => { ctx.blocks.edit('n1', 'x'); });
        }});
    "#;

    #[test]
    fn writes_tag_stamps_each_intent_and_resets_every_turn() {
        let mut e = BoaEngine::new().unwrap();
        e.load(WRITER).unwrap();

        let out = e
            .run_command(
                "go",
                Some(&serde_json::json!({ "tag": "first" })),
                &ReadModel::default(),
                &Value::Null,
            )
            .unwrap();
        assert_eq!(out.tags, vec![Some("first".into()), Some("later".into())]);
        assert!(out.writes_used);

        let out = e
            .run_command("quiet", None, &ReadModel::default(), &Value::Null)
            .unwrap();
        assert_eq!(out.tags, vec![None], "the tag did not leak into a new turn");
        assert!(!out.writes_used, "a turn that never touched ctx.writes");
        assert_eq!(out.ack, None);
    }

    #[test]
    fn rejected_is_what_the_host_set_before_the_turn_and_stable_within_it() {
        let mut e = BoaEngine::new().unwrap();
        e.load(WRITER).unwrap();
        e.set_rejected(r#"[{"seq":1}]"#.into());

        let out = e
            .run_command("go", None, &ReadModel::default(), &Value::Null)
            .unwrap();
        assert_eq!(out.logs, vec![r#"[{"seq":1}]"#, r#"[{"seq":1}]"#]);

        // It was for that turn only: the next one sees an empty list unless
        // the host sets it again.
        let out = e
            .run_command("go", None, &ReadModel::default(), &Value::Null)
            .unwrap();
        assert_eq!(out.logs, vec!["[]", "[]"]);
    }

    #[test]
    fn the_ledger_is_copied_into_js_once_per_turn_however_often_it_is_read() {
        let mut e = BoaEngine::new().unwrap();
        e.load(WRITER).unwrap();
        e.set_rejected(r#"[{"seq":1}]"#.into());

        // `go` reads it twice, then twice more here.
        let out = e
            .run_command("go", None, &ReadModel::default(), &Value::Null)
            .unwrap();
        assert_eq!(out.logs, vec![r#"[{"seq":1}]"#, r#"[{"seq":1}]"#]);
        assert_eq!(e.shared.borrow().rejected_reads, 1);

        // A new turn gets the list the host set for it, not the cached one.
        e.set_rejected(r#"[{"seq":2}]"#.into());
        let out = e
            .run_command("go", None, &ReadModel::default(), &Value::Null)
            .unwrap();
        assert_eq!(out.logs, vec![r#"[{"seq":2}]"#, r#"[{"seq":2}]"#]);
    }

    #[test]
    fn only_a_number_is_an_ack() {
        let mut e = BoaEngine::new().unwrap();
        e.load(
            r#"globalThis.__outl_register({ activate(ctx) {
                ctx.commands.register('s', () => { ctx.writes.ack('7'); ctx.writes.ack([3]); ctx.writes.ack(' 12 '); });
                ctx.commands.register('n', () => { ctx.writes.ack(7); });
            }});"#,
        )
        .unwrap();

        let out = e
            .run_command("s", None, &ReadModel::default(), &Value::Null)
            .unwrap();
        assert_eq!(out.ack, None, "text and arrays are not sequence numbers");
        assert!(out.writes_used);
        let out = e
            .run_command("n", None, &ReadModel::default(), &Value::Null)
            .unwrap();
        assert_eq!(out.ack, Some(7));
    }

    #[test]
    fn an_ack_is_a_whole_number_of_at_least_one() {
        for ok in [
            "1",
            "7",
            " 12 ",
            "1e3",
            "2.9",
            "1e308",
            "18446744073709551616",
        ] {
            assert!(parse_ack(ok).is_some(), "{ok}");
        }
        assert_eq!(parse_ack("2.9"), Some(2));
        assert_eq!(parse_ack("1e3"), Some(1000));
        assert_eq!(parse_ack("1e308"), Some(u64::MAX), "saturates");
        for bad in [
            "",
            "NaN",
            "Infinity",
            "-Infinity",
            "0",
            "0.9",
            "-1",
            "abc",
            "undefined",
            "null",
            "[1]",
        ] {
            assert_eq!(parse_ack(bad), None, "{bad}");
        }
    }
}
