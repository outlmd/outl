//! `graph_snapshot` through the IPC surface.
//!
//! What a link *is* belongs to `outl_actions` and is tested there
//! (`graph_edges_property.rs`). What only this layer can get wrong is
//! where the answer comes from: the graph is a fold over the **same**
//! cached backlinks index the panel reads, so a cold call has to leave
//! that slot filled, a warm call has to touch no disk, and a commit has
//! to be able to move it. A second build path would pass every one of
//! the `outl_actions` tests and still pay the `O(blocks)` read twice.

use std::path::PathBuf;
use std::sync::Arc;

use outl_actions::{
    append_block, apply_page_md_with_sidecar, edit_text, open_or_create_page, BacklinkIndex,
    PageGraph, PageKind, SyncTransport,
};
use outl_core::hlc::HlcGenerator;
use outl_core::id::{ActorId, NodeId};
use outl_core::workspace::Workspace;
use outl_exec::RuntimeRegistry;
use outl_tauri_shared::commands::graph::graph_snapshot;
use outl_tauri_shared::commands::page::page_backlinks;
use outl_tauri_shared::commit::finish_in_page;
use outl_tauri_shared::host::AppHost;
use parking_lot::Mutex;
// `graph_snapshot` is `async` (it runs on the blocking pool, never the
// IPC thread). A plain `#[test]` has no executor, so drive it on Tauri's
// own runtime, like `trash_command.rs`.
use tauri::async_runtime::block_on;
use tempfile::TempDir;

/// A host with a backlinks slot (both GUI clients wire one) and no
/// projection writer, so every commit projects synchronously and the
/// `.md` on disk is what the op log holds the moment it returns.
struct TestHost {
    workspace: Arc<Mutex<Option<Workspace>>>,
    hlc: HlcGenerator,
    root: PathBuf,
    registry: Arc<RuntimeRegistry>,
    backlinks: Option<Arc<Mutex<Option<BacklinkIndex>>>>,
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
        self.backlinks.clone()
    }
}

impl TestHost {
    fn with_slot() -> (TempDir, Self) {
        Self::build(Some(Arc::new(Mutex::new(None))))
    }

    fn without_slot() -> (TempDir, Self) {
        Self::build(None)
    }

    fn build(backlinks: Option<Arc<Mutex<Option<BacklinkIndex>>>>) -> (TempDir, Self) {
        let tmp = TempDir::new().expect("temp dir");
        let actor = ActorId::new();
        let host = TestHost {
            workspace: Arc::new(Mutex::new(Some(
                Workspace::open_in_memory(actor).expect("in-memory workspace"),
            ))),
            hlc: HlcGenerator::new(actor),
            root: tmp.path().to_path_buf(),
            registry: Arc::new(RuntimeRegistry::new()),
            backlinks,
        };
        (tmp, host)
    }

    /// A page with one block per line of `lines`, projected to disk.
    fn page(&self, slug: &str, title: &str, lines: &[&str]) -> NodeId {
        let mut guard = self.workspace.lock();
        let ws = guard.as_mut().expect("workspace");
        let page = open_or_create_page(ws, &self.hlc, slug, title, PageKind::Page).expect("page");
        for line in lines {
            append_block(ws, &self.hlc, Some(page), Some(line)).expect("block");
        }
        apply_page_md_with_sidecar(ws, &self.root, page).expect("projection");
        page
    }

    fn slot_is_filled(&self) -> bool {
        self.backlinks
            .as_ref()
            .is_some_and(|slot| slot.lock().is_some())
    }

    fn graph(&self, focus: Option<&str>, depth: Option<u8>) -> PageGraph {
        self.graph_with(focus, depth, None)
    }

    fn graph_with(
        &self,
        focus: Option<&str>,
        depth: Option<u8>,
        journals: Option<bool>,
    ) -> PageGraph {
        block_on(graph_snapshot(
            self,
            focus.map(str::to_string),
            depth,
            journals,
        ))
        .expect("graph_snapshot")
    }

    /// A journal day with one block per line of `lines`, projected.
    fn journal(&self, slug: &str, lines: &[&str]) {
        let mut guard = self.workspace.lock();
        let ws = guard.as_mut().expect("workspace");
        let page =
            open_or_create_page(ws, &self.hlc, slug, slug, PageKind::Journal).expect("journal");
        for line in lines {
            append_block(ws, &self.hlc, Some(page), Some(line)).expect("block");
        }
        apply_page_md_with_sidecar(ws, &self.root, page).expect("projection");
    }

    /// Remove every projected `.md`: whatever answers after this did not
    /// read the disk.
    fn delete_every_md(&self) {
        for dir in ["pages", "journals"] {
            let path = self.root.join(dir);
            if path.exists() {
                std::fs::remove_dir_all(&path).expect("remove projection dir");
            }
        }
    }
}

/// `(source slug, target slug)` per edge, so an assertion reads as the
/// link it is about rather than as two indices.
fn links(g: &PageGraph) -> Vec<(String, String)> {
    g.edges
        .iter()
        .map(|e| {
            (
                g.nodes[e.source as usize].slug.clone(),
                g.nodes[e.target as usize].slug.clone(),
            )
        })
        .collect()
}

fn slugs(g: &PageGraph) -> Vec<&str> {
    g.nodes.iter().map(|n| n.slug.as_str()).collect()
}

fn pair(a: &str, b: &str) -> (String, String) {
    (a.to_string(), b.to_string())
}

/// The cold path pays the build once and leaves it where the backlinks
/// panel looks. Asserted by deleting the disk afterwards: a
/// `page_backlinks` that rebuilt would read nothing and find no hit.
#[test]
fn a_cold_graph_call_fills_the_slot_the_backlinks_panel_reads() {
    let (_tmp, host) = TestHost::with_slot();
    host.page("target", "Target", &["the page everyone cites"]);
    host.page("notes", "Notes", &["see [[Target]]"]);
    assert!(!host.slot_is_filled(), "the slot starts cold");

    let g = host.graph(None, None);
    assert_eq!(links(&g), vec![pair("notes", "target")]);
    assert!(
        host.slot_is_filled(),
        "the graph build is cached, not thrown away"
    );

    host.delete_every_md();
    let reply = block_on(page_backlinks(&host, "target".to_string())).expect("backlinks");
    assert_eq!(
        reply.backlinks.len(),
        1,
        "page_backlinks answered from the slot the graph filled, without a rebuild"
    );
}

/// A warm slot is the whole answer: with every `.md` gone, the graph is
/// the same graph.
#[test]
fn a_warm_graph_call_reads_no_disk() {
    let (_tmp, host) = TestHost::with_slot();
    host.page("a", "A", &["links [[b]] and #c"]);
    host.page("b", "B", &["back to [[a]]"]);
    host.page("c", "C", &[]);

    let warm = host.graph(None, None);
    assert_eq!(
        links(&warm),
        vec![pair("a", "b"), pair("a", "c"), pair("b", "a")]
    );

    host.delete_every_md();
    assert_eq!(host.graph(None, None), warm);
}

/// A commit drops the slot (`invalidate_backlink_index`), so the next
/// graph sees the link it wrote. Without this the graph would be frozen
/// at whatever the first open read.
#[test]
fn a_commit_moves_the_graph() {
    let (_tmp, host) = TestHost::with_slot();
    let a = host.page("a", "A", &["nothing yet"]);
    host.page("b", "B", &[]);
    assert!(links(&host.graph(None, None)).is_empty());
    assert!(host.slot_is_filled());

    let block = host.with_first_block(a);
    finish_in_page(&host, a, |ws| {
        edit_text(ws, host.hlc(), block, "now cites [[b]]").map(|_| ())
    })
    .expect("commit");

    assert_eq!(links(&host.graph(None, None)), vec![pair("a", "b")]);
}

impl TestHost {
    fn with_first_block(&self, page: NodeId) -> NodeId {
        let guard = self.workspace.lock();
        let ws = guard.as_ref().expect("workspace");
        outl_actions::children_of(ws, page)
            .first()
            .map(|(id, _)| *id)
            .expect("the page has a block")
    }
}

/// `focus` narrows to the local graph through `PageGraph::neighborhood`,
/// and `depth` defaults to one hop. A focus that is not a page is an
/// empty graph, not an error: the page may have been deleted between
/// the click and the fetch.
#[test]
fn focus_and_depth_select_the_local_graph() {
    let (_tmp, host) = TestHost::with_slot();
    host.page("a", "A", &["[[b]]"]);
    host.page("b", "B", &["[[c]]"]);
    host.page("c", "C", &["[[d]]"]);
    host.page("d", "D", &[]);
    host.page("island", "Island", &[]);

    assert_eq!(
        slugs(&host.graph(None, None)).len(),
        5,
        "global keeps every page"
    );
    assert_eq!(slugs(&host.graph(Some("b"), None)), ["a", "b", "c"]);
    assert_eq!(slugs(&host.graph(Some("b"), Some(1))), ["a", "b", "c"]);
    assert_eq!(slugs(&host.graph(Some("b"), Some(2))), ["a", "b", "c", "d"]);
    assert_eq!(
        slugs(&host.graph(Some("b"), Some(0))),
        ["a", "b", "c"],
        "depth is clamped to at least one hop"
    );
    let local = host.graph(Some("b"), Some(1));
    assert_eq!(links(&local), vec![pair("a", "b"), pair("b", "c")]);
    assert_eq!(host.graph(Some("nope"), Some(2)), PageGraph::default());
}

/// `journals: Some(false)` hides journal days **before** the local walk,
/// so a page reached only through a hidden day is not in the local graph
/// at all. Hiding after the walk kept it, as a dot linked to nothing.
#[test]
fn hiding_journals_happens_before_the_local_walk() {
    let (_tmp, host) = TestHost::with_slot();
    host.page("a", "A", &["[[c]]"]);
    host.page("b", "B", &[]);
    host.page("c", "C", &[]);
    host.journal("2026-07-20", &["met [[a]] and [[b]]"]);

    let with = host.graph_with(Some("a"), Some(2), None);
    assert_eq!(slugs(&with), ["2026-07-20", "a", "b", "c"]);

    let without = host.graph_with(Some("a"), Some(2), Some(false));
    assert_eq!(slugs(&without), ["a", "c"]);
    assert_eq!(links(&without), vec![pair("a", "c")]);

    let global = host.graph_with(None, None, Some(false));
    assert_eq!(slugs(&global), ["a", "b", "c"]);
    assert_eq!(
        slugs(&host.graph_with(Some("2026-07-20"), Some(1), Some(false))),
        ["2026-07-20", "a", "b"],
        "a journal focus keeps itself and its pages"
    );
}

/// A host that caches no index still answers, from a one-shot build,
/// and has nothing to leave behind.
#[test]
fn a_host_without_a_slot_still_answers() {
    let (_tmp, host) = TestHost::without_slot();
    host.page("a", "A", &["[[b]]"]);
    host.page("b", "B", &[]);
    assert_eq!(links(&host.graph(None, None)), vec![pair("a", "b")]);
}

/// Before the opener publishes a workspace the command says so with the
/// shared loading sentinel, which every client already treats as "ask
/// again", never as a failure.
#[test]
fn no_workspace_yet_is_the_loading_sentinel() {
    let (_tmp, host) = TestHost::with_slot();
    *host.workspace.lock() = None;
    let err = block_on(graph_snapshot(&host, None, None, None)).expect_err("nothing is open");
    assert_eq!(err, outl_tauri_shared::ERR_LOADING);
}
