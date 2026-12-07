//! The synced backlinks view (RFC 0683) through the real commands: where
//! the filter lives, the order and the section folds, and which replies
//! carry them.
//!
//! The predicate is `backlinks_filter_command.rs`'s; the storage and its
//! compare-and-set are `outl_actions::view_prefs`'s own tests. This file
//! asserts only what the wiring can break.

mod view_host;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use outl_actions::backup::BackupRoot;
use outl_actions::{
    append_block, find_by_slug, open_or_create_page, view_prefs, BacklinkFilter, FoldSection,
    HistoryStacks, PageKind, SyncTransport,
};
use outl_config::BacklinksOrder;
use outl_core::hlc::HlcGenerator;
use outl_core::id::{ActorId, NodeId};
use outl_core::workspace::Workspace;
use outl_exec::RuntimeRegistry;
use outl_tauri_shared::commands::journal_stream::journal_stream_days;
use outl_tauri_shared::commands::page::{page_backlinks, set_backlinks_order};
use outl_tauri_shared::commands::page_open::{
    open_existing_page, open_journal_for, open_page_by_slug,
};
use outl_tauri_shared::commands::view_prefs::set_section_folded;
use outl_tauri_shared::helpers::{build_page_view, build_page_view_from_tree};
use outl_tauri_shared::host::AppHost;
use outl_tauri_shared::workspace_open::{open_workspace_at, WorkspaceGuards};
use outl_tauri_shared::workspace_reload::reload_workspace_into;
use parking_lot::Mutex;
use tauri::async_runtime::block_on;
use tempfile::TempDir;
use view_host::*;

// ---------------------------------------------------------------------
// Where it lives (RFC 0683).
// ---------------------------------------------------------------------

#[test]
fn the_filter_lives_in_the_workspace_not_in_a_file() {
    let (_tmp, host) = host();
    set(&host, "target", page_clause("ops", false));

    let guard = host.workspace.lock();
    let ws = guard.as_ref().expect("workspace");
    let stored = view_prefs::backlinks_filter(ws, find_by_slug(ws, "target").expect("page"));
    assert_eq!(stored.clauses.len(), 1, "an op on the page root holds it");
    drop(guard);
    assert!(
        !host.root.join(".outl/state").exists(),
        "no per-device state file is written any more"
    );
}

#[test]
fn an_empty_filter_removes_the_key() {
    let (_tmp, host) = host();
    set(&host, "target", page_clause("ops", false));
    set(&host, "target", BacklinkFilter::default());

    let guard = host.workspace.lock();
    let ws = guard.as_ref().expect("workspace");
    let page = find_by_slug(ws, "target").expect("page");
    assert!(view_prefs::backlinks_filter(ws, page).is_empty());
    assert!(
        ws.tree()
            .property(page, outl_actions::view_prefs::BACKLINKS_FILTER_KEY)
            .is_none(),
        "empty is a removed key, not a stored empty value"
    );
}

/// What the other device sees: replay this workspace's ops into a second
/// replica and ask the same command there.
#[test]
fn a_second_replica_replies_with_the_same_filter() {
    let (_tmp, a) = host();
    set(&a, "target", page_clause("ops", false));
    let ops: Vec<_> = a
        .workspace
        .lock()
        .as_ref()
        .expect("workspace")
        .log()
        .iter()
        .cloned()
        .collect();

    let mut replica = Workspace::open_in_memory(ActorId::new()).expect("replica");
    for op in ops {
        replica.apply(op).expect("replayed");
    }
    let b = TestHost {
        workspace: Arc::new(Mutex::new(Some(replica))),
        hlc: HlcGenerator::new(ActorId::new()),
        root: a.root.clone(),
        registry: a.registry.clone(),
        backlinks: Arc::new(Mutex::new(None)),
        transport: None,
    };

    let here = get(&a, "target");
    let there = get(&b, "target");
    assert_eq!(ids(&here), ids(&there), "the same rows");
    assert_eq!(here.backlinks_filter, there.backlinks_filter);
    assert_eq!(here.saved_backlinks_filter, there.saved_backlinks_filter);
}

#[test]
fn echoing_the_reply_as_base_and_filter_writes_nothing() {
    let (_tmp, host) = host();
    let reply = set(&host, "target", page_clause("ops", false));
    let before = host
        .workspace
        .lock()
        .as_ref()
        .expect("workspace")
        .log()
        .len();
    let announced = announces(&host).len();

    set_from(
        &host,
        "target",
        reply.backlinks_filter.clone(),
        reply.backlinks_filter.clone(),
    )
    .expect("an echo");

    let after = host
        .workspace
        .lock()
        .as_ref()
        .expect("workspace")
        .log()
        .len();
    assert_eq!(before, after, "an unchanged value appends no op");
    assert_eq!(announces(&host).len(), announced, "and announces nothing");
}

/// A peer's clause X arrives after the client's last reply. The client then
/// removes an unrelated clause Y using the stale reply as `base`. A plain
/// replace would drop X; the three-way merge keeps it.
#[test]
fn a_peer_clause_survives_an_unrelated_removal_end_to_end() {
    let (_tmp, host) = host();
    let mut both = page_clause("ops", false);
    both.clauses.extend(text_clause("alpha", false).clauses);
    let seen = set(&host, "target", both).backlinks_filter;
    assert_eq!(seen.clauses.len(), 2);

    // The peer adds `gamma` to the stored value; this client has not heard.
    {
        let page = page_id(&host, "target");
        let mut guard = host.workspace.lock();
        let ws = guard.as_mut().expect("workspace");
        let stored = view_prefs::backlinks_filter(ws, page);
        let mut next = stored.clone();
        next.clauses.extend(text_clause("gamma", false).clauses);
        let peer = HlcGenerator::new(ActorId::new());
        std::thread::sleep(std::time::Duration::from_millis(3));
        view_prefs::set_backlinks_filter(ws, &peer, page, &stored, &next).expect("peer write");
    }

    let mut without_ops = seen.clone();
    without_ops.clauses.remove(0);
    std::thread::sleep(std::time::Duration::from_millis(3));
    let reply = set_from(&host, "target", seen, without_ops).expect("set");

    let words: Vec<String> = reply
        .saved_backlinks_filter
        .clauses
        .iter()
        .map(|c| serde_json::to_value(&c.facet).expect("json").to_string())
        .collect();
    assert_eq!(words.len(), 2, "alpha and the peer's gamma: {words:?}");
    assert!(words.iter().any(|w| w.contains("gamma")), "{words:?}");
    assert!(words.iter().all(|w| !w.contains("ops")), "{words:?}");
}

#[test]
fn a_set_reply_carries_the_unrelabelled_saved_filter() {
    let (_tmp, host) = host();
    let reply = set(&host, "target", page_clause("ops", false));
    let saved = serde_json::to_value(&reply.saved_backlinks_filter).expect("json");
    let shown = serde_json::to_value(&reply.backlinks_filter).expect("json");
    assert_eq!(saved["clauses"][0]["facet"]["slug"], "ops");
    assert_eq!(shown["clauses"][0]["facet"]["label"], "Ops", "relabelled");
    assert_ne!(
        saved["clauses"][0]["facet"]["label"], shown["clauses"][0]["facet"]["label"],
        "the stored spelling is what the client compares"
    );
}

/// After a peer reload the index is cold and the reply waits for an
/// `O(blocks)` rebuild; the other device must not wait with it.
#[test]
fn a_set_announces_before_the_index_rebuilds() {
    let (_tmp, host) = host();
    assert!(host.backlinks.lock().is_none(), "cold at the start");
    // Straight to the command, not through `set`, whose base fetch would
    // warm the index first.
    set_from(
        &host,
        "target",
        BacklinkFilter::default(),
        page_clause("ops", false),
    )
    .expect("set");

    let seen = announces(&host);
    assert!(!seen.is_empty(), "a set that wrote announces");
    assert!(
        seen.iter().all(|(_, cold)| *cold),
        "while the index was cold: {seen:?}"
    );
    assert!(
        host.backlinks.lock().is_some(),
        "and the reply then warmed it"
    );
}

/// Invariant 15: the name table is `O(pages)` and is built between the two
/// brief locks, never inside one. `view_prefs::set_backlinks_filter` takes
/// no metas and no scope, so the type forbids it; this reads the call
/// sites, because a type cannot bound what a caller does around it.
#[test]
fn a_set_builds_no_name_table_under_the_workspace_lock() {
    let owner =
        std::fs::read_to_string(workspace_root().join("crates/outl-actions/src/view_prefs.rs"))
            .expect("the owner");
    let sig = owner
        .split("pub fn set_backlinks_filter(")
        .nth(1)
        .and_then(|r| r.split(") ->").next())
        .expect("the owner's signature");
    assert!(
        !sig.contains("PageMeta") && !sig.contains("FilterScope"),
        "the compare-and-set takes the reconciled value only: {sig}"
    );

    let src = production("commands/view_prefs.rs");
    let body = src.find("fn write_filter_with").expect("the write loop");
    let at = body
        + src[body..]
            .find("offload::locked_mut(workspace, |ws| {")
            .expect("1b");
    let locked = &src[at..src[at..].find("})?;").map_or(src.len(), |e| at + e)];
    for banned in [
        "FilterScope",
        "reconcile_for_write",
        "list_pages",
        "relabel",
    ] {
        assert!(
            !locked.contains(banned),
            "`{banned}` inside the lock: {locked}"
        );
    }
    assert_eq!(
        count(&src, "FilterScope::new("),
        1,
        "one table in the write path"
    );
}

// ---------------------------------------------------------------------
// Order and folds: workspace values, not config and not localStorage.
// ---------------------------------------------------------------------

fn order_of(host: &TestHost) -> BacklinksOrder {
    block_on(page_backlinks(host, "target".into()))
        .expect("page_backlinks")
        .backlinks_order
}

fn set_order(host: &TestHost, order: &str) -> BacklinksOrder {
    block_on(set_backlinks_order(host, order.into(), "target".into()))
        .expect("set_backlinks_order")
        .backlinks_order
}

/// Both directions, so a default that happens to match cannot pass it. The
/// old body saved `config.toml`, which is a silent no-op under
/// `managed = true`; this one cannot, because it never touches the config.
#[test]
fn the_workspace_order_wins_over_config() {
    let (_tmp, host) = host();
    assert_eq!(set_order(&host, "oldest"), BacklinksOrder::Oldest);
    assert_eq!(order_of(&host), BacklinksOrder::Oldest, "and it sticks");
    assert_eq!(set_order(&host, "newest"), BacklinksOrder::Newest);
    assert_eq!(order_of(&host), BacklinksOrder::Newest);
    assert_eq!(
        announces(&host).len(),
        2,
        "two flips announce twice, a read never"
    );
}

#[test]
fn an_unknown_order_falls_back_to_newest_and_the_body_never_saves_the_config() {
    let (_tmp, host) = host();
    assert_eq!(set_order(&host, "sideways"), BacklinksOrder::Newest);
    let src = production("commands/page.rs");
    assert_eq!(count(&src, "outl_config::save("), 0, "no config write");
}

#[test]
fn set_section_folded_writes_once_and_returns_the_stored_folds() {
    let (_tmp, host) = host();
    let len = |h: &TestHost| h.workspace.lock().as_ref().expect("workspace").log().len();
    let before = len(&host);

    let folds = set_section_folded(&host, FoldSection::NestedPages, true).expect("fold");
    assert!(folds.nested_pages);
    assert!(
        !folds.backlinks && folds.namespace_mentions,
        "the rest is default"
    );
    assert_eq!(len(&host), before + 1, "one op");
    assert_eq!(announces(&host).len(), 1);

    set_section_folded(&host, FoldSection::NestedPages, true).expect("again");
    assert_eq!(len(&host), before + 1, "the same value appends nothing");
    assert_eq!(announces(&host).len(), 1, "and announces nothing");

    let folds = set_section_folded(&host, FoldSection::NamespaceMentions, false).expect("open");
    assert!(!folds.namespace_mentions && folds.nested_pages);
}

/// Open commands carry the synced state; every other reply says "not read
/// here". A client hydrating from a stream batch or a mutation reply built
/// before its own click would flip the fold back.
#[test]
fn open_commands_carry_view_prefs_and_mutations_do_not() {
    let (_tmp, host) = host();
    set(&host, "target", page_clause("ops", false));
    set_section_folded(&host, FoldSection::NestedPages, true).expect("fold");

    let opened = [
        block_on(open_page_by_slug(&host, "target".into())).expect("by slug"),
        block_on(open_existing_page(&host, "target".into())).expect("existing"),
        block_on(open_journal_for(&host, "2026-12-01".into())).expect("journal"),
    ];
    for view in &opened {
        assert!(
            view.section_folds.is_some_and(|f| f.nested_pages),
            "{}",
            view.page.slug
        );
    }
    assert_eq!(
        opened[0]
            .saved_backlinks_filter
            .as_ref()
            .map(|f| f.clauses.len()),
        Some(1),
        "the stored filter, for the phone to compare"
    );

    {
        let mut guard = host.workspace.lock();
        let ws = guard.as_mut().expect("workspace");
        let day = find_by_slug(ws, "2026-12-01").expect("the opened journal day");
        append_block(ws, &host.hlc, Some(day), Some("a line")).expect("a row to preview");
    }
    let guard = host.workspace.lock();
    let ws = guard.as_ref().expect("workspace");
    let page = find_by_slug(ws, "target").expect("page");
    let from_tree = build_page_view_from_tree(ws, page).expect("tree view");
    let from_disk = build_page_view(ws, &host.root, page).expect("disk view");
    for view in [&from_tree, &from_disk] {
        assert!(view.section_folds.is_none() && view.saved_backlinks_filter.is_none());
    }
    drop(guard);

    let days = block_on(journal_stream_days(&host, vec!["2026-12-01".into()])).expect("stream");
    let view = days[0].view.as_ref().expect("a day with a page");
    assert!(view.section_folds.is_none() && view.saved_backlinks_filter.is_none());
}

/// `open_ref` and the preview need an `AppHandle` or no workspace, so they
/// are asked by reading who stamps the view: exactly the open path.
#[test]
fn only_the_open_paths_stamp_view_prefs() {
    let stamps = |file: &str| count(&production(file), ".with_view_prefs(");
    assert_eq!(
        stamps("commands/page_open.rs"),
        1,
        "`view_in`, the four opens"
    );
    assert_eq!(stamps("commands/page.rs"), 1, "`open_ref`");
    for silent in [
        "commands/journal_stream.rs",
        "page_preview.rs",
        "helpers.rs",
        "commit.rs",
    ] {
        assert_eq!(stamps(silent), 0, "{silent} must not stamp");
    }
}

// ---------------------------------------------------------------------
// A peer's op on the workspace root.
// ---------------------------------------------------------------------

struct DiskHost {
    workspace: Arc<Mutex<Option<Workspace>>>,
    hlc: HlcGenerator,
    root: PathBuf,
    registry: Arc<RuntimeRegistry>,
    history: Mutex<HashMap<NodeId, HistoryStacks<String>>>,
}

impl AppHost for DiskHost {
    fn workspace(&self) -> &Mutex<Option<Workspace>> {
        &self.workspace
    }
    fn workspace_arc(&self) -> Arc<Mutex<Option<Workspace>>> {
        self.workspace.clone()
    }
    fn hlc(&self) -> &HlcGenerator {
        &self.hlc
    }
    fn storage_root(&self) -> Result<PathBuf, String> {
        Ok(self.root.clone())
    }
    fn sync_transport(&self) -> Option<Arc<dyn SyncTransport>> {
        None
    }
    fn exec_registry(&self) -> Arc<RuntimeRegistry> {
        self.registry.clone()
    }
    fn history(&self) -> Option<&Mutex<HashMap<NodeId, HistoryStacks<String>>>> {
        Some(&self.history)
    }
}

/// The first production `SetProp` on `NodeId::root()` arrives through the
/// reload path every other peer op takes: it must publish, show in the
/// reader, and leave no history entry (no page changed) or error.
#[test]
fn a_peer_root_setprop_reloads_cleanly() {
    let dir = TempDir::new().expect("tempdir");
    let root = dir.path();
    let guards: Mutex<Option<WorkspaceGuards>> = Mutex::new(None);
    let actor = ActorId::new();
    let hlc = HlcGenerator::new(actor);
    let mut ws = open_workspace_at(actor, &hlc, root, 0, &guards, &BackupRoot::new())
        .expect("open workspace");
    let page = open_or_create_page(&mut ws, &hlc, "alpha", "Alpha", PageKind::Page).expect("page");
    append_block(&mut ws, &hlc, Some(page), Some("a block")).expect("block");
    let host = DiskHost {
        workspace: Arc::new(Mutex::new(Some(ws))),
        hlc,
        root: root.to_path_buf(),
        registry: Arc::new(RuntimeRegistry::new()),
        history: Mutex::new(HashMap::new()),
    };

    {
        let peer_actor = ActorId::new();
        let peer_hlc = HlcGenerator::new(peer_actor);
        let peer_guards: Mutex<Option<WorkspaceGuards>> = Mutex::new(None);
        let mut peer = open_workspace_at(
            peer_actor,
            &peer_hlc,
            root,
            0,
            &peer_guards,
            &BackupRoot::new(),
        )
        .expect("peer open");
        view_prefs::set_backlinks_order(&mut peer, &peer_hlc, BacklinksOrder::Oldest)
            .expect("peer order");
        view_prefs::set_section_folded(&mut peer, &peer_hlc, FoldSection::Backlinks, true)
            .expect("peer fold");
    }

    block_on(reload_workspace_into(&host)).expect("the reload publishes");

    let guard = host.workspace.lock();
    let ws = guard.as_ref().expect("published");
    assert_eq!(
        view_prefs::backlinks_order(ws),
        Some(BacklinksOrder::Oldest)
    );
    assert!(view_prefs::section_folds(ws).backlinks);
    drop(guard);
    assert!(
        host.history.lock().is_empty(),
        "a root prop is no page change: nothing to undo"
    );
}
