//! The backlinks filter (#685) through the real commands.
//!
//! `outl_actions::backlinks_filter` owns the predicate and has its own
//! tests; what is asserted here is what only the wiring can break: that a
//! saved filter reaches `page_backlinks` through the slot, that the reply
//! says what it was narrowed by, that a filtered-out row never spends the
//! subtree budget, and that the file is read once per `(root, actor)`.
//!
//! The *cheap once* half is a source census in the style of
//! `backlinks_reply_children.rs`: a type cannot bound how many times a
//! caller asks, so the call sites are counted.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use outl_actions::{
    append_block, apply_page_md_with_sidecar, backlink_filters_path, find_by_slug, list_pages,
    merge_pages, open_or_create_page, rename_page, BacklinkFilter, BacklinkFilterFacet,
    BacklinkIndex, PageKind, SyncTransport,
};
use outl_core::hlc::HlcGenerator;
use outl_core::id::{ActorId, NodeId};
use outl_core::workspace::Workspace;
use outl_exec::RuntimeRegistry;
use outl_tauri_shared::backlink_filters::BacklinkFilterSlot;
use outl_tauri_shared::commands::backlink_filter::{backlink_facets, set_backlinks_filter};
use outl_tauri_shared::commands::page::{page_backlinks, SUBTREE_NODE_BUDGET};
use outl_tauri_shared::host::AppHost;
use outl_tauri_shared::state::BacklinksReply;
use outl_tauri_shared::ProjectionWriter;
use parking_lot::Mutex;
use tauri::async_runtime::block_on;
use tempfile::TempDir;

struct TestHost {
    workspace: Arc<Mutex<Option<Workspace>>>,
    hlc: HlcGenerator,
    root: PathBuf,
    registry: Arc<RuntimeRegistry>,
    backlinks: Arc<Mutex<Option<BacklinkIndex>>>,
    /// `None` is a host that wired no slot (the trait default).
    slot: Option<Arc<BacklinkFilterSlot>>,
}

impl AppHost for TestHost {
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
    fn backlink_index(&self) -> Option<Arc<Mutex<Option<BacklinkIndex>>>> {
        Some(self.backlinks.clone())
    }
    fn projection_writer(&self) -> Option<&ProjectionWriter> {
        None
    }
    fn backlink_filters(&self) -> Option<Arc<BacklinkFilterSlot>> {
        self.slot.clone()
    }
}

/// Re-project every live page and drop the cached index, the two things
/// a commit does before the next `page_backlinks`.
fn reproject(host: &TestHost) {
    let guard = host.workspace.lock();
    let ws = guard.as_ref().expect("workspace");
    for m in list_pages(ws) {
        let id = find_by_slug(ws, &m.slug).expect("a listed page resolves");
        apply_page_md_with_sidecar(ws, &host.root, id).expect("projected");
    }
    drop(guard);
    *host.backlinks.lock() = None;
}

/// `target` is cited three times by `notes`: one block also names `ops`,
/// one names `ops` and `infra`, one names neither. `extra` writes more
/// into the workspace before it is projected.
fn host_with(extra: impl FnOnce(&mut Workspace, &HlcGenerator, NodeId)) -> (TempDir, TestHost) {
    let tmp = TempDir::new().expect("tmp");
    let root = tmp.path().to_path_buf();
    let actor = ActorId::new();
    let hlc = HlcGenerator::new(actor);
    let mut ws = Workspace::open_in_memory(actor).expect("in-memory workspace");

    open_or_create_page(&mut ws, &hlc, "target", "target", PageKind::Page).expect("target");
    open_or_create_page(&mut ws, &hlc, "ops", "Ops", PageKind::Page).expect("ops");
    open_or_create_page(&mut ws, &hlc, "infra", "Infra", PageKind::Page).expect("infra");
    let notes =
        open_or_create_page(&mut ws, &hlc, "notes", "notes", PageKind::Page).expect("notes");
    for text in [
        "alpha [[target]] [[ops]]",
        "beta [[target]] [[ops]] [[infra]]",
        "gamma [[target]] plain",
    ] {
        append_block(&mut ws, &hlc, Some(notes), Some(text)).expect("a citing block");
    }
    extra(&mut ws, &hlc, notes);

    let host = TestHost {
        workspace: Arc::new(Mutex::new(Some(ws))),
        hlc,
        root,
        registry: Arc::new(RuntimeRegistry::new()),
        backlinks: Arc::new(Mutex::new(None)),
        slot: Some(Arc::default()),
    };
    reproject(&host);
    (tmp, host)
}

fn host() -> (TempDir, TestHost) {
    host_with(|_, _, _| {})
}

fn page_clause(slug: &str, exclude: bool) -> BacklinkFilter {
    BacklinkFilter {
        clauses: vec![outl_actions::BacklinkFilterClause {
            facet: BacklinkFilterFacet::page(slug, "", None).expect("a valid slug"),
            exclude,
        }],
    }
}

fn text_clause(raw: &str, exclude: bool) -> BacklinkFilter {
    BacklinkFilter {
        clauses: vec![outl_actions::BacklinkFilterClause {
            facet: BacklinkFilterFacet::text(raw).expect("a word"),
            exclude,
        }],
    }
}

fn ids(reply: &BacklinksReply) -> Vec<String> {
    let mut v: Vec<_> = reply.backlinks.iter().map(|b| b.block_id.clone()).collect();
    v.sort();
    v
}

fn set(host: &TestHost, slug: &str, filter: BacklinkFilter) -> BacklinksReply {
    block_on(set_backlinks_filter(host, slug.into(), filter)).expect("set")
}

fn get(host: &TestHost, slug: &str) -> BacklinksReply {
    block_on(page_backlinks(host, slug.into())).expect("page_backlinks")
}

fn nodes(forest: &[outl_actions::OutlineNode]) -> usize {
    forest.iter().map(|n| 1 + nodes(&n.children)).sum()
}

fn kids_shipped(reply: &BacklinksReply, word: &str) -> usize {
    reply
        .backlinks
        .iter()
        .filter(|b| b.source_block.text.contains(word))
        .map(|b| nodes(&b.source_block.children))
        .sum()
}

// ---------------------------------------------------------------------
// Still right.
// ---------------------------------------------------------------------

#[test]
fn an_empty_filter_is_the_unfiltered_reply() {
    let (_tmp, host) = host();
    let plain = get(&host, "target");
    let empty = set(&host, "target", BacklinkFilter::default());

    assert_eq!(plain.backlinks.len(), 3);
    assert_eq!(plain.backlinks_total, plain.backlinks.len());
    assert!(plain.backlinks_filter.is_empty());
    assert_eq!(
        serde_json::to_value(&plain.backlinks).unwrap(),
        serde_json::to_value(&empty.backlinks).unwrap(),
        "ids, order and children, node for node"
    );
    assert_eq!(empty.backlinks_total, 3);
}

#[test]
fn set_then_page_backlinks_applies_the_stored_filter() {
    let (_tmp, host) = host();
    let reply = set(&host, "target", page_clause("ops", false));
    assert_eq!(reply.backlinks.len(), 2);

    let again = get(&host, "target");
    assert_eq!(ids(&again), ids(&reply), "the next fetch is filtered too");
    assert_eq!(again.backlinks_total, 3);
}

#[test]
fn include_and_exclude_of_one_page_partition_the_rows() {
    let (_tmp, host) = host();
    let all = ids(&get(&host, "target"));
    let with = ids(&set(&host, "target", page_clause("ops", false)));
    let without = ids(&set(&host, "target", page_clause("ops", true)));

    assert!(with.iter().all(|id| !without.contains(id)), "never both");
    let mut union: Vec<_> = with.iter().chain(&without).cloned().collect();
    union.sort();
    assert_eq!(union, all, "never neither");
}

#[test]
fn the_reply_carries_the_unfiltered_total_and_the_relabelled_filter() {
    let (_tmp, host) = host();
    let reply = set(&host, "target", page_clause("ops", false));

    assert_eq!(reply.backlinks_total, 3);
    assert_eq!(reply.backlinks.len(), 2);
    let json = serde_json::to_value(&reply.backlinks_filter).unwrap();
    let facet = &json["clauses"][0]["facet"];
    assert_eq!(
        facet["label"], "Ops",
        "the saved spelling is replaced by the title"
    );
    assert_eq!(facet["slug"], "ops");
    assert!(facet["page_id"].is_string(), "resolved at save time");
}

#[test]
fn a_text_clause_needs_no_page_facts() {
    let (_tmp, host) = host();
    let reply = set(&host, "target", text_clause("gamma", false));
    assert_eq!(reply.backlinks.len(), 1);
    assert_eq!(reply.backlinks_total, 3);
}

#[test]
fn filtered_out_rows_do_not_spend_the_subtree_budget() {
    // Four bulk rows of 450 children (1,804 nodes) plus six keep rows of
    // 100 (606), keep rows on both sides of the bulk in time. Whichever
    // way the order is read, an unfiltered reply cannot ship every keep
    // row's children; the filtered one must, because the bulk rows left
    // before the budget was spent.
    let (_tmp, host) = host_with(|ws, hlc, notes| {
        let cite = |ws: &mut Workspace, text: &str, kids: usize| {
            let b = append_block(ws, hlc, Some(notes), Some(text)).expect("cite");
            for k in 0..kids {
                append_block(ws, hlc, Some(b), Some(&format!("kid {k}"))).expect("kid");
            }
        };
        for i in 0..3 {
            cite(ws, &format!("keep early {i} [[target]]"), 100);
        }
        for i in 0..4 {
            cite(ws, &format!("bulk {i} [[target]]"), 450);
        }
        for i in 0..3 {
            cite(ws, &format!("keep late {i} [[target]]"), 100);
        }
    });

    let unfiltered = get(&host, "target");
    assert!(
        kids_shipped(&unfiltered, "keep") < 600,
        "the fixture has to overflow the budget or this proves nothing"
    );

    let filtered = set(&host, "target", text_clause("keep", false));
    assert_eq!(filtered.backlinks.len(), 6);
    assert_eq!(kids_shipped(&filtered, "keep"), 600);
    assert!(kids_shipped(&filtered, "keep") <= SUBTREE_NODE_BUDGET);
    assert_eq!(filtered.backlinks_total, unfiltered.backlinks.len());
}

// ---------------------------------------------------------------------
// Names change, filters follow.
// ---------------------------------------------------------------------

#[test]
fn the_filter_follows_the_page_through_a_rename() {
    let (_tmp, host) = host();
    set(&host, "target", page_clause("ops", false));
    {
        let mut guard = host.workspace.lock();
        let ws = guard.as_mut().expect("workspace");
        rename_page(ws, &host.hlc, "target", "goal", Some("goal")).expect("rename");
    }
    reproject(&host);

    let reply = get(&host, "goal");
    assert_eq!(reply.backlinks.len(), 2, "keyed by page id, not by slug");
    assert_eq!(reply.backlinks_total, 3);
}

#[test]
fn a_page_chip_follows_its_page_through_a_rename() {
    let (_tmp, host) = host();
    set(&host, "target", page_clause("ops", false));
    {
        let mut guard = host.workspace.lock();
        let ws = guard.as_mut().expect("workspace");
        rename_page(ws, &host.hlc, "ops", "operations", Some("Operations")).expect("rename");
    }
    reproject(&host);

    let reply = get(&host, "target");
    let json = serde_json::to_value(&reply.backlinks_filter).unwrap();
    let facet = &json["clauses"][0]["facet"];
    assert_eq!(facet["slug"], "operations");
    assert_eq!(facet["label"], "Operations");
    assert_eq!(reply.backlinks.len(), 2, "and it still matches");
}

#[test]
fn a_page_chip_follows_its_page_through_a_merge() {
    let (_tmp, host) = host();
    set(&host, "target", page_clause("ops", false));
    {
        let mut guard = host.workspace.lock();
        let ws = guard.as_mut().expect("workspace");
        merge_pages(ws, &host.hlc, "ops", "infra").expect("merge");
    }
    reproject(&host);

    let reply = get(&host, "target");
    assert_eq!(
        reply.backlinks.len(),
        2,
        "the clause named the merge source and now matches what names the target"
    );
    let json = serde_json::to_value(&reply.backlinks_filter).unwrap();
    assert_eq!(json["clauses"][0]["facet"]["slug"], "infra");
}

#[test]
fn a_chip_merged_into_this_page_disappears_and_later_saves_go_through() {
    let (_tmp, host) = host();
    set(&host, "infra", page_clause("ops", true));
    set(&host, "infra", {
        let mut f = page_clause("ops", true);
        f.clauses.extend(text_clause("deploy", false).clauses);
        f
    });
    {
        let mut guard = host.workspace.lock();
        let ws = guard.as_mut().expect("workspace");
        merge_pages(ws, &host.hlc, "ops", "infra").expect("merge");
    }
    reproject(&host);

    let reply = get(&host, "infra");
    let json = serde_json::to_value(&reply.backlinks_filter).unwrap();
    assert_eq!(
        json["clauses"].as_array().map(Vec::len),
        Some(1),
        "the inert chip is gone: {json}"
    );
    // The client echoes what it was shown, plus one more clause.
    let mut next = reply.backlinks_filter.clone();
    next.clauses.extend(text_clause("prod", true).clauses);
    block_on(set_backlinks_filter(&host, "infra".into(), next)).expect("save is not refused");
}

#[test]
fn a_clause_naming_this_page_is_refused_with_a_sentence() {
    let (_tmp, host) = host();
    let err = block_on(set_backlinks_filter(
        &host,
        "target".into(),
        page_clause("target", false),
    ))
    .expect_err("refused");
    assert!(err.contains("already points at this page"), "{err}");
    assert!(
        get(&host, "target").backlinks_filter.is_empty(),
        "nothing saved"
    );
}

// ---------------------------------------------------------------------
// The file.
// ---------------------------------------------------------------------

fn file_of(host: &TestHost) -> PathBuf {
    backlink_filters_path(&host.root, &host.hlc.actor())
}

#[test]
fn an_empty_filter_deletes_its_key_on_disk() {
    let (_tmp, host) = host();
    set(&host, "target", page_clause("ops", false));
    let body = std::fs::read_to_string(file_of(&host)).expect("written");
    assert!(body.contains("\"ops\""), "{body}");

    set(&host, "target", BacklinkFilter::default());
    let body: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(file_of(&host)).expect("rewritten")).unwrap();
    assert!(
        body["pages"].as_object().expect("pages").is_empty(),
        "{body}"
    );
}

#[test]
fn the_slot_reads_the_file_once_per_root() {
    let (_tmp, host) = host();
    set(&host, "target", page_clause("ops", false));
    std::fs::remove_file(file_of(&host)).expect("the file was written");

    assert_eq!(
        get(&host, "target").backlinks.len(),
        2,
        "served from memory: the slot did not look at the disk again"
    );

    // A different root is a different book: the slot reloads, and finds
    // nothing there.
    let slot = host.slot.as_ref().expect("slot");
    let other = TempDir::new().expect("other root");
    let actor = host.hlc.actor();
    let page_id = {
        let guard = host.workspace.lock();
        let ws = guard.as_ref().expect("workspace");
        let id = find_by_slug(ws, "target").expect("target");
        outl_actions::page_meta(ws, id).expect("meta").id
    };
    assert!(slot.filter_for(other.path(), &actor, &page_id).is_empty());
}

#[test]
fn two_actors_on_one_root_keep_separate_files() {
    let (_tmp, a) = host();
    let b = TestHost {
        workspace: a.workspace.clone(),
        hlc: HlcGenerator::new(ActorId::new()),
        root: a.root.clone(),
        registry: a.registry.clone(),
        backlinks: a.backlinks.clone(),
        slot: Some(Arc::default()),
    };
    set(&b, "target", page_clause("ops", false));

    assert_eq!(
        get(&a, "target").backlinks.len(),
        3,
        "B's set is not A's view"
    );
    assert!(!file_of(&a).exists(), "A's file was never written");
    assert!(file_of(&b).exists());
    assert_ne!(file_of(&a), file_of(&b));
}

#[test]
fn a_host_without_a_slot_still_applies_the_file() {
    let (_tmp, mut host) = host();
    host.slot = None;
    let reply = set(&host, "target", page_clause("ops", false));
    assert_eq!(reply.backlinks.len(), 2);
    assert_eq!(
        get(&host, "target").backlinks.len(),
        2,
        "read back from the file"
    );
}

// ---------------------------------------------------------------------
// Facets, and what is not filtered.
// ---------------------------------------------------------------------

#[test]
fn facets_count_unfiltered_hits_and_skip_the_current_page() {
    let (_tmp, host) = host();
    set(&host, "target", text_clause("zzz-matches-nothing", false));

    let facets = block_on(backlink_facets(&host, "target".into())).expect("facets");
    let count = |slug: &str| facets.iter().find(|f| f.slug == slug).map(|f| f.count);
    assert_eq!(count("ops"), Some(2), "counted over the unfiltered hits");
    assert_eq!(count("infra"), Some(1));
    assert_eq!(count("notes"), Some(3), "the host page is a facet too");
    assert_eq!(
        count("target"),
        None,
        "the current page is never a candidate"
    );
}

#[test]
fn namespace_mentions_are_never_filtered() {
    let (_tmp, host) = host_with(|ws, hlc, notes| {
        append_block(ws, hlc, Some(notes), Some("deep [[target/child]]")).expect("a block");
    });
    let before = get(&host, "target");
    assert!(
        !before.namespace_backlinks.is_empty(),
        "the fixture reaches the namespace set"
    );

    let after = set(&host, "target", text_clause("zzz-matches-nothing", false));
    assert!(after.backlinks.is_empty());
    assert_eq!(
        after.namespace_backlinks.len(),
        before.namespace_backlinks.len()
    );
    assert_eq!(
        after.namespace_backlinks_total,
        before.namespace_backlinks_total
    );
}

// ---------------------------------------------------------------------
// Cheap once (source census).
// ---------------------------------------------------------------------

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root is two levels above this crate")
}

fn production(file: &str) -> String {
    let path = workspace_root()
        .join("crates/outl-tauri-shared/src")
        .join(file);
    let src = std::fs::read_to_string(&path).expect("source file");
    // Comments are dropped so a doc line naming a call is not read as one.
    src.split("#[cfg(test)]")
        .next()
        .expect("a first segment")
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn count(src: &str, needle: &str) -> usize {
    src.lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .map(|l| l.matches(needle).count())
        .sum()
}

/// Facets cost an `O(hits)` pass nobody looks at until the popover opens.
#[test]
fn facets_are_only_computed_by_the_facets_command() {
    let src = production("commands/page_backlinks.rs");
    assert_eq!(
        count(&src, "backlink_facets("),
        1,
        "one call, in the facets offload, never in `shape_reply`"
    );
    let facets_at = src
        .find("compute_backlink_facets_offloaded")
        .expect("the facets entry");
    let call_at = src.find("backlink_facets(").expect("the call");
    let shape_at = src.find("fn shape_reply").expect("shape_reply");
    assert!(call_at > facets_at, "the call lives in the facets offload");
    assert!(
        !src[shape_at..call_at.max(shape_at)].contains("backlink_facets("),
        "unreachable from the reply path"
    );
}

/// Page facts are gathered under the index lock, and only for a filter
/// that has a page clause.
#[test]
fn no_mentions_are_gathered_without_a_page_clause() {
    let src = production("commands/page_backlinks.rs");
    assert_eq!(
        count(&src, ".hit_mentions("),
        1,
        "one gather, in `look_up_hits`"
    );
    assert!(
        src.contains("want_mentions.then("),
        "the gather is gated on the caller's flag"
    );
    assert!(
        count(&src, "look_up(") >= 2 && src.contains("has_page_clause()"),
        "the reply path derives the flag from the filter"
    );
}
