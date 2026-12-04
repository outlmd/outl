//! `open_existing_page` through the IPC surface.
//!
//! The graph view hands the backend a slug it read from a snapshot, and a
//! peer can delete or rename that page before the click. The creating
//! opens (`open_page_by_slug`, `open_journal_for`) would then write a
//! fresh page under the stale slug; this command must refuse instead, and
//! write nothing.

use std::path::PathBuf;
use std::sync::Arc;

use outl_actions::{
    append_block, apply_page_md_with_sidecar, delete_page, find_by_slug, open_or_create_page,
    rename_page, PageKind, SyncTransport,
};
use outl_core::hlc::HlcGenerator;
use outl_core::id::ActorId;
use outl_core::workspace::Workspace;
use outl_exec::RuntimeRegistry;
use outl_tauri_shared::commands::graph::graph_snapshot;
use outl_tauri_shared::commands::page_open::open_existing_page;
use outl_tauri_shared::host::AppHost;
use parking_lot::Mutex;
use tauri::async_runtime::block_on;
use tempfile::TempDir;

struct TestHost {
    workspace: Arc<Mutex<Option<Workspace>>>,
    hlc: HlcGenerator,
    root: PathBuf,
    registry: Arc<RuntimeRegistry>,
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
}

impl TestHost {
    fn new() -> (TempDir, Self) {
        let tmp = TempDir::new().expect("temp dir");
        let actor = ActorId::new();
        let host = TestHost {
            workspace: Arc::new(Mutex::new(Some(
                Workspace::open_in_memory(actor).expect("in-memory workspace"),
            ))),
            hlc: HlcGenerator::new(actor),
            root: tmp.path().to_path_buf(),
            registry: Arc::new(RuntimeRegistry::new()),
        };
        (tmp, host)
    }

    fn page(&self, slug: &str, kind: PageKind, lines: &[&str]) {
        let mut guard = self.workspace.lock();
        let ws = guard.as_mut().expect("workspace");
        let page = open_or_create_page(ws, &self.hlc, slug, slug, kind).expect("page");
        for line in lines {
            append_block(ws, &self.hlc, Some(page), Some(line)).expect("block");
        }
        apply_page_md_with_sidecar(ws, &self.root, page).expect("projection");
    }

    fn snapshot_slugs(&self) -> Vec<String> {
        block_on(graph_snapshot(self, None, None, None))
            .expect("graph_snapshot")
            .nodes
            .into_iter()
            .map(|n| n.slug)
            .collect()
    }

    /// What a peer's ops do once synced, applied straight to the tree.
    fn as_a_peer(&self, f: impl FnOnce(&mut Workspace, &HlcGenerator)) {
        let mut guard = self.workspace.lock();
        f(guard.as_mut().expect("workspace"), &self.hlc);
    }

    fn op_count(&self) -> usize {
        self.workspace
            .lock()
            .as_ref()
            .expect("workspace")
            .log()
            .len()
    }

    fn exists(&self, slug: &str) -> bool {
        find_by_slug(self.workspace.lock().as_ref().expect("workspace"), slug).is_some()
    }
}

#[test]
fn a_page_and_a_journal_that_exist_open() {
    let (_tmp, host) = TestHost::new();
    host.page("target", PageKind::Page, &["cited by [[notes]]"]);
    host.page("notes", PageKind::Page, &["see [[target]]"]);
    host.page("2026-07-20", PageKind::Journal, &["met [[target]]"]);
    let before = host.op_count();

    for slug in ["target", "2026-07-20"] {
        let view = block_on(open_existing_page(&host, slug.to_string())).expect("opens");
        assert_eq!(view.page.slug, slug);
    }
    assert_eq!(
        host.op_count(),
        before,
        "opening an existing page writes no op"
    );
}

#[test]
fn a_page_deleted_after_the_snapshot_is_refused_and_not_recreated() {
    let (_tmp, host) = TestHost::new();
    host.page("gone", PageKind::Page, &["see [[notes]]"]);
    host.page("notes", PageKind::Page, &["see [[gone]]"]);
    host.page("2026-07-20", PageKind::Journal, &["met [[gone]]"]);
    let slugs = host.snapshot_slugs();
    assert!(slugs.iter().any(|s| s == "gone"));
    assert!(slugs.iter().any(|s| s == "2026-07-20"));

    host.as_a_peer(|ws, hlc| {
        delete_page(ws, hlc, "gone").expect("delete page");
        delete_page(ws, hlc, "2026-07-20").expect("delete journal");
    });
    let before = host.op_count();

    for slug in ["gone", "2026-07-20"] {
        let err = block_on(open_existing_page(&host, slug.to_string()))
            .expect_err("a deleted page is refused");
        assert!(err.contains(slug) && err.contains("not found"), "{err}");
        assert!(!host.exists(slug), "`{slug}` was not recreated");
    }
    assert_eq!(host.op_count(), before, "a refused open writes nothing");
}

#[test]
fn a_page_renamed_after_the_snapshot_is_refused_under_its_old_slug() {
    let (_tmp, host) = TestHost::new();
    host.page("old", PageKind::Page, &["see [[notes]]"]);
    host.page("notes", PageKind::Page, &["see [[old]]"]);
    assert!(host.snapshot_slugs().iter().any(|s| s == "old"));

    host.as_a_peer(|ws, hlc| {
        rename_page(ws, hlc, "old", "new", Some("new")).expect("rename");
    });
    let before = host.op_count();

    let err = block_on(open_existing_page(&host, "old".to_string()))
        .expect_err("the old slug no longer names a page");
    assert!(err.contains("not found"), "{err}");
    assert!(!host.exists("old"), "the old slug was not recreated");
    assert_eq!(host.op_count(), before, "a refused open writes nothing");
    block_on(open_existing_page(&host, "new".to_string())).expect("the new slug opens");
}
