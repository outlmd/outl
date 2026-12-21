//! The apply step's durability and its report of touched pages.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use serde_json::{json, Value};

use outl_actions::block;
use outl_actions::page::{self, PageKind};
use outl_core::hlc::{Hlc, HlcGenerator};
use outl_core::id::{ActorId, NodeId};
use outl_core::op::LogOp;
use outl_core::storage::{MemoryStorage, Storage, StorageError};
use outl_core::workspace::Workspace;

use super::turn_tests::{all_perms, apply, env, host, pend, text, Env, BOTH};

// --- durability ---------------------------------------------------------------

#[derive(Default)]
struct Counters {
    append_op: AtomicUsize,
    append_ops: AtomicUsize,
    fail: AtomicBool,
}

struct CountingStorage {
    inner: MemoryStorage,
    counters: Arc<Counters>,
}

impl Storage for CountingStorage {
    fn append_op(&mut self, op: &LogOp) -> Result<(), StorageError> {
        self.counters.append_op.fetch_add(1, Ordering::SeqCst);
        self.inner.append_op(op)
    }
    fn append_ops(&mut self, ops: &[LogOp]) -> Result<(), StorageError> {
        self.counters.append_ops.fetch_add(1, Ordering::SeqCst);
        if self.counters.fail.load(Ordering::SeqCst) {
            return Err(StorageError::Backend("disk full".into()));
        }
        self.inner.append_ops(ops)
    }
    fn ops_since(&self, ts: Hlc) -> Result<Vec<LogOp>, StorageError> {
        self.inner.ops_since(ts)
    }
    fn ops_for_node(&self, id: NodeId) -> Result<Vec<LogOp>, StorageError> {
        self.inner.ops_for_node(id)
    }
    fn ops_for_actor(&self, id: ActorId) -> Result<Vec<LogOp>, StorageError> {
        self.inner.ops_for_actor(id)
    }
    fn last_ts_per_actor(&self) -> Result<HashMap<ActorId, Hlc>, StorageError> {
        self.inner.last_ts_per_actor()
    }
    fn all_ops(&self) -> Result<Vec<LogOp>, StorageError> {
        self.inner.all_ops()
    }
}

/// An `env` whose storage counts how it is written.
fn counted_env() -> (Env, Arc<Counters>) {
    let counters = Arc::new(Counters::default());
    let actor = ActorId::new();
    let storage = CountingStorage {
        inner: MemoryStorage::new(),
        counters: counters.clone(),
    };
    let mut ws = Workspace::open_with_storage(actor, Box::new(storage), None).unwrap();
    let hlc = HlcGenerator::new(actor);
    let page = page::open_or_create(&mut ws, &hlc, "inbox", "Inbox", PageKind::Page).unwrap();
    let a = block::create_under(&mut ws, &hlc, page, Some("first")).unwrap();
    let b = block::create_under(&mut ws, &hlc, page, Some("second")).unwrap();
    let mut host = host(BOTH, all_perms());
    host.mark_synced(&ws);
    (
        Env {
            ws,
            hlc,
            host,
            page,
            a,
            b,
        },
        counters,
    )
}

fn five_edits(e: &Env) -> Value {
    let (a, b) = (e.a.to_string(), e.b.to_string());
    json!([
        { "k": "edit", "id": a, "text": "one" },
        { "k": "edit", "id": b, "text": "two" },
        { "k": "toggle", "id": a },
        { "k": "create", "parent": b, "text": "kid" },
        { "k": "prop", "id": b, "key": "k", "value": "v" },
    ])
}

#[test]
fn a_turn_costs_one_append_per_destination_not_one_per_intent() {
    let (mut e, counters) = counted_env();
    let steps = five_edits(&e);
    let p = pend(&mut e, steps);
    let (single, batched) = (
        counters.append_op.load(Ordering::SeqCst),
        counters.append_ops.load(Ordering::SeqCst),
    );

    let run = apply(&mut e, p);

    assert_eq!(run.applied, 5, "errors: {:?}", run.errors);
    assert_eq!(
        counters.append_op.load(Ordering::SeqCst),
        single,
        "no op of the turn was persisted on its own"
    );
    assert_eq!(
        counters.append_ops.load(Ordering::SeqCst),
        batched + 1,
        "the whole turn went down in one append"
    );
}

#[test]
fn a_failed_flush_is_reported_not_swallowed() {
    let (mut e, counters) = counted_env();
    let steps = five_edits(&e);
    let p = pend(&mut e, steps);
    counters.fail.store(true, Ordering::SeqCst);

    let run = apply(&mut e, p);

    assert!(
        run.errors.iter().any(|l| l.contains("not persisted")),
        "errors: {:?}",
        run.errors
    );
    // The ops are in memory (the log is the truth); only durability failed.
    assert_eq!(text(&e, e.b), "two");
}

// --- touched pages ------------------------------------------------------------

fn id_of(e: &Env, slug: &str) -> NodeId {
    page::find_by_slug(&e.ws, slug).unwrap()
}

#[test]
fn touched_pages_for_a_move_are_the_source_and_the_destination() {
    let mut e = env();
    let a = e.a;
    let p = pend(
        &mut e,
        json!([{ "k": "move", "id": a.to_string(), "target": { "toPage": "archive" } }]),
    );
    let run = apply(&mut e, p);
    assert_eq!(
        run.touched_pages,
        vec![e.page, id_of(&e, "archive")],
        "errors: {:?}",
        run.errors
    );
}

#[test]
fn touched_pages_for_a_delete_is_the_page_the_block_left() {
    let mut e = env();
    let a = e.a;
    let p = pend(&mut e, json!([{ "k": "delete", "id": a.to_string() }]));
    let run = apply(&mut e, p);
    assert_eq!(run.touched_pages, vec![e.page]);
}

#[test]
fn touched_pages_for_append_tree_is_the_page_it_created() {
    let mut e = env();
    let p = pend(
        &mut e,
        json!([{ "k": "tree", "slug": "fresh", "tree": [{ "text": "x", "children": [{ "text": "y" }] }] }]),
    );
    let run = apply(&mut e, p);
    assert_eq!(run.touched_pages, vec![id_of(&e, "fresh")]);
}

#[test]
fn touched_pages_have_no_repeats_and_skip_skipped_intents() {
    let mut e = env();
    let (a, b) = (e.a, e.b);
    let p = pend(
        &mut e,
        json!([
            { "k": "edit", "id": a.to_string(), "text": "1" },
            { "k": "edit", "id": b.to_string(), "text": "2" },
            { "k": "toggle", "id": b.to_string() },
        ]),
    );
    let run = apply(&mut e, p);
    assert_eq!(run.touched_pages, vec![e.page], "one page, once");

    let mut e = env();
    let a = e.a;
    let p = pend(
        &mut e,
        json!([{ "k": "move", "id": a.to_string(), "target": { "toPage": "archive" } }]),
    );
    block::edit_text(&mut e.ws, &e.hlc, a, "user").unwrap();
    block::move_under(&mut e.ws, &e.hlc, a, e.b).unwrap();
    let run = apply(&mut e, p);
    assert!(
        run.touched_pages.is_empty(),
        "nothing the plugin did landed"
    );
}

#[test]
fn a_page_the_turn_deleted_is_not_listed_as_touched() {
    let mut e = env();
    let page = e.page;
    let p = pend(&mut e, json!([{ "k": "delete", "id": page.to_string() }]));
    let run = apply(&mut e, p);
    assert_eq!(run.applied, 1, "errors: {:?}", run.errors);
    assert!(run.touched_pages.is_empty(), "{:?}", run.touched_pages);
}
