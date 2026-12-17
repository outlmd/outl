//! `block_ref_counts` / `block_ref_backlinks`: the two commands behind the
//! count at the end of a block and the list it opens (issue #564).
//!
//! The rule for what counts lives in `outl_actions::block_refs` and is
//! tested there. This pins the adapter: ids are strings on the wire, a
//! block nobody cites is absent from the reply, one unparseable id cannot
//! blank the rest, and the list is resolved against real page metadata.

use std::path::PathBuf;
use std::sync::Arc;

use outl_actions::{
    append_block, apply_page_md_with_sidecar, open_or_create_page, PageKind, SyncTransport,
};
use outl_core::hlc::HlcGenerator;
use outl_core::id::{ActorId, NodeId};
use outl_core::storage::JsonlStorage;
use outl_core::workspace::Workspace;
use outl_exec::RuntimeRegistry;
use outl_md::sidecar::derive_ref_handle;
use outl_tauri_shared::commands::block_refs::{block_ref_backlinks, block_ref_counts};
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

/// `target` holds a cited block and an uncited one; `notes` cites the
/// first through a ref and `daily` through an embed.
fn host() -> (TempDir, TestHost, NodeId, NodeId) {
    let dir = TempDir::new().unwrap();
    let root = dir.path().to_path_buf();
    let actor = ActorId::new();
    let hlc = HlcGenerator::new(actor);
    let storage = JsonlStorage::open(root.join("ops"), actor).unwrap();
    let mut ws =
        Workspace::open_with_storage(actor, Box::new(storage), Some(root.clone())).unwrap();

    let target = open_or_create_page(&mut ws, &hlc, "target", "Target", PageKind::Page).unwrap();
    let cited = append_block(&mut ws, &hlc, Some(target), Some("cited block")).unwrap();
    let lonely = append_block(&mut ws, &hlc, Some(target), Some("nobody cites me")).unwrap();
    apply_page_md_with_sidecar(&ws, &root, target).unwrap();

    let handle = derive_ref_handle(cited);
    let notes = open_or_create_page(&mut ws, &hlc, "notes", "Notes", PageKind::Page).unwrap();
    let ctx = append_block(&mut ws, &hlc, Some(notes), Some("context")).unwrap();
    append_block(&mut ws, &hlc, Some(ctx), Some(&format!("see (({handle}))"))).unwrap();
    apply_page_md_with_sidecar(&ws, &root, notes).unwrap();
    let daily = open_or_create_page(&mut ws, &hlc, "daily", "Daily", PageKind::Page).unwrap();
    append_block(&mut ws, &hlc, Some(daily), Some(&format!("!(({handle}))"))).unwrap();
    apply_page_md_with_sidecar(&ws, &root, daily).unwrap();

    let host = TestHost {
        workspace: Arc::new(Mutex::new(Some(ws))),
        hlc,
        root,
        registry: Arc::new(RuntimeRegistry::with_builtins()),
    };
    (dir, host, cited, lonely)
}

#[test]
fn counts_distinct_citers_and_omits_uncited_and_unparseable_ids() {
    let (_dir, host, cited, lonely) = host();
    let ids = vec![
        cited.to_string(),
        lonely.to_string(),
        "not-an-id".to_string(),
    ];
    let counts = block_on(block_ref_counts(&host, ids)).unwrap();
    assert_eq!(counts.len(), 1);
    assert_eq!(counts.get(&cited.to_string()), Some(&2));
}

#[test]
fn an_empty_batch_is_an_empty_reply() {
    let (_dir, host, _, _) = host();
    assert!(block_on(block_ref_counts(&host, vec![]))
        .unwrap()
        .is_empty());
}

#[test]
fn the_list_carries_page_title_and_breadcrumb() {
    let (_dir, host, cited, _) = host();
    let rows = block_on(block_ref_backlinks(&host, cited.to_string())).unwrap();
    let shape: Vec<(String, usize)> = rows
        .iter()
        .map(|r| {
            (
                r.source_page.as_ref().unwrap().title.clone(),
                r.ancestors.len(),
            )
        })
        .collect();
    assert_eq!(
        shape,
        vec![("Daily".to_string(), 0), ("Notes".to_string(), 1)]
    );
    assert_eq!(rows[1].ancestors[0].text, "context");
}

#[test]
fn a_bad_id_is_an_error_not_an_empty_list() {
    let (_dir, host, _, _) = host();
    assert!(block_on(block_ref_backlinks(&host, "nope".into())).is_err());
}
