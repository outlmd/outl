//! Engine bridge tests: a plugin written against the raw `definePlugin` contract.

use super::*;
use crate::model::{BlockView, MoveTarget};

fn rm_with(blocks: Vec<BlockView>) -> ReadModel {
    ReadModel {
        blocks,
        ..Default::default()
    }
}

/// A plugin written against the raw `definePlugin` contract, no SDK bundle.
const PLUGIN: &str = r#"
    globalThis.__outl_register({
        activate(ctx) {
            ctx.commands.register('archive', () => {
                const done = ctx.blocks.query({ todo: 'DONE' });
                for (const b of done) {
                    ctx.blocks.move(b.id, { toPage: ctx.config.get().archivePage });
                }
                ctx.ui.notify(done.length + ' archived');
            });
            ctx.ops.onOp((op) => {
                if (op.kind === 'Edit') ctx.log.info('edited ' + op.node);
            });
        }
    });
"#;

#[test]
fn command_reads_model_and_emits_intents() {
    let mut e = BoaEngine::new().unwrap();
    e.load(PLUGIN).unwrap();

    let rm = rm_with(vec![
        BlockView {
            id: "a".into(),
            text: "x".into(),
            todo: Some("DONE".into()),
            parent: None,
            page: "p".into(),
            props: Default::default(),
        },
        BlockView {
            id: "b".into(),
            text: "y".into(),
            todo: Some("TODO".into()),
            parent: None,
            page: "p".into(),
            props: Default::default(),
        },
        BlockView {
            id: "c".into(),
            text: "z".into(),
            todo: Some("DONE".into()),
            parent: None,
            page: "p".into(),
            props: Default::default(),
        },
    ]);
    let config = serde_json::json!({ "archivePage": "archive" });
    let out = e.run_command("archive", None, &rm, &config).unwrap();

    // Two DONE blocks → two move intents to `archive`.
    assert_eq!(out.intents.len(), 2);
    assert_eq!(
        out.intents[0],
        HostIntent::Move {
            node: "a".into(),
            target: MoveTarget::ToPage {
                to_page: "archive".into()
            },
        }
    );
    assert_eq!(out.notifications, vec!["2 archived"]);
}

#[test]
fn unknown_command_is_a_noop() {
    let mut e = BoaEngine::new().unwrap();
    e.load(PLUGIN).unwrap();
    let out = e
        .run_command("nope", None, &ReadModel::default(), &Value::Null)
        .unwrap();
    assert!(out.intents.is_empty());
}

#[test]
fn op_hook_fires_and_logs() {
    let mut e = BoaEngine::new().unwrap();
    e.load(PLUGIN).unwrap();
    let op = LogOpView {
        kind: "Edit".into(),
        node: "n7".into(),
        text: Some("hi".into()),
        todo: None,
    };
    let out = e
        .dispatch_op(&op, &ReadModel::default(), &Value::Null)
        .unwrap();
    assert_eq!(out.logs, vec!["edited n7"]);
}

#[test]
fn script_error_surfaces() {
    let mut e = BoaEngine::new().unwrap();
    assert!(e.load("this is not valid js {{{").is_err());
}

#[test]
fn gas_interrupts_runaway_recursion() {
    // Unbounded recursion hits the recursion limit and is a stop
    // instead of blowing the stack / hanging the thread.
    let mut e = BoaEngine::new().unwrap();
    e.load(
        r#"globalThis.__outl_register({ activate(ctx) {
            ctx.commands.register('boom', () => { function f(){ return f(); } f(); });
        }});"#,
    )
    .unwrap();
    let out = e
        .run_command("boom", None, &ReadModel::default(), &Value::Null)
        .unwrap();
    assert!(
        out.limit_hit.is_some(),
        "runaway recursion should be interrupted"
    );
}
