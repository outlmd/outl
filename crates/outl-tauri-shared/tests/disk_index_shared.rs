//! The read-only commands share one disk index per host (issue #690).
//!
//! A performance fix owes three tests (root `CLAUDE.md`, invariant 15),
//! and they are here in that order:
//!
//! - **still right:** a host with the warm slot answers what a host
//!   without one answers, including after the disk moves under it;
//! - **still cheap:** a second command against an unchanged disk reads
//!   no page back, on the branch that does something as well as on the
//!   one that does nothing;
//! - **cheap once:** six commands asked in one navigation build the
//!   index once between them, not once each.
//!
//! "Built once" is read off `DiskIndexCache::last_refresh`: a rebuild
//! resets it to `None`, a reuse leaves the stats of the refresh it ran.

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
use outl_tauri_shared::commands::block::copy_block_ref;
use outl_tauri_shared::commands::exec::{resolve_embeds, resolve_page_embeds};
use outl_tauri_shared::commands::page::search_blocks;
use outl_tauri_shared::commands::tasks::list_open_tasks;
use outl_tauri_shared::disk_index::{with_disk_index, DiskIndexSlot};
use outl_tauri_shared::host::AppHost;
use outl_tauri_shared::ProjectionWriter;
use parking_lot::Mutex;
use tauri::async_runtime::block_on;
use tempfile::TempDir;

struct TestHost {
    workspace: Arc<Mutex<Option<Workspace>>>,
    hlc: HlcGenerator,
    root: PathBuf,
    registry: Arc<RuntimeRegistry>,
    slot: Option<Arc<DiskIndexSlot>>,
    writer: Option<ProjectionWriter>,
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
    fn disk_index(&self) -> Option<Arc<DiskIndexSlot>> {
        self.slot.clone()
    }
    fn projection_writer(&self) -> Option<&ProjectionWriter> {
        self.writer.as_ref()
    }
}

struct Fixture {
    _dir: TempDir,
    root: PathBuf,
    hlc: HlcGenerator,
    workspace: Arc<Mutex<Option<Workspace>>>,
    page: NodeId,
    block: NodeId,
}

/// One page, `infra`, with a TODO block and a child, projected to disk.
fn fixture() -> Fixture {
    let dir = TempDir::new().expect("tempdir");
    let root = dir.path().to_path_buf();
    let actor = ActorId::new();
    let hlc = HlcGenerator::new(actor);
    let storage = JsonlStorage::open(root.join("ops"), actor).expect("storage");
    let mut ws =
        Workspace::open_with_storage(actor, Box::new(storage), Some(root.clone())).expect("ws");
    let page = open_or_create_page(&mut ws, &hlc, "infra", "Infra", PageKind::Page).expect("page");
    let block = append_block(&mut ws, &hlc, Some(page), Some("TODO deploy the relay")).expect("b");
    append_block(&mut ws, &hlc, Some(block), Some("child note")).expect("child");
    apply_page_md_with_sidecar(&ws, &root, page).expect("project");
    Fixture {
        _dir: dir,
        root,
        hlc,
        workspace: Arc::new(Mutex::new(Some(ws))),
        page,
        block,
    }
}

fn host(f: &Fixture, warm: bool) -> TestHost {
    TestHost {
        workspace: f.workspace.clone(),
        hlc: f.hlc.clone(),
        root: f.root.clone(),
        registry: Arc::new(RuntimeRegistry::with_builtins()),
        slot: warm.then(Default::default),
        writer: None,
    }
}

fn last_refresh(host: &TestHost) -> Option<outl_md::index_cache::RefreshStats> {
    host.slot
        .as_ref()
        .expect("warm host")
        .lock()
        .as_ref()
        .expect("the first read fills the slot")
        .last_refresh()
}

/// A journey through every command that reads the index answers the same
/// with the slot as without it, before and after the disk moves.
#[test]
fn a_warm_host_answers_what_a_cold_host_answers() {
    let f = fixture();
    let warm = host(&f, true);
    let cold = host(&f, false);
    let handle = derive_ref_handle(f.block);

    let ask = |h: &TestHost| {
        let embeds = block_on(resolve_embeds(h, vec![handle.clone()])).expect("embeds");
        let pages = block_on(resolve_page_embeds(h, vec!["Infra".into()])).expect("pages");
        let hits = block_on(search_blocks(h, "relay".into())).expect("search");
        let tasks = block_on(list_open_tasks(h)).expect("tasks");
        let copied = block_on(copy_block_ref(h, f.block.to_string())).expect("copy");
        format!(
            "{:?}|{:?}|{:?}|{:?}|{copied}",
            embeds.get(&handle).map(|e| (&e.text, e.children.len())),
            pages.get("Infra").map(|p| (&p.title, p.blocks.len())),
            hits.iter().map(|h| &h.handle).collect::<Vec<_>>(),
            tasks.tasks.iter().map(|t| &t.text).collect::<Vec<_>>(),
        )
    };
    assert_eq!(ask(&warm), ask(&cold));

    // The disk moves: a block lands on a second page. The warm host was
    // told nothing, and must still agree.
    {
        let mut guard = f.workspace.lock();
        let ws = guard.as_mut().expect("ws");
        let other = open_or_create_page(ws, &f.hlc, "relay", "Relay", PageKind::Page).expect("p");
        append_block(ws, &f.hlc, Some(other), Some("TODO relay follow-up")).expect("b");
        apply_page_md_with_sidecar(ws, &f.root, other).expect("project");
    }
    assert_eq!(ask(&warm), ask(&cold));
    let found = block_on(search_blocks(&warm, "follow-up".into())).expect("search");
    assert_eq!(found.len(), 1, "a page written after the build is found");
}

/// Six commands in one navigation: one build, and every later read is a
/// revalidation that parses nothing when nothing changed.
#[test]
fn the_commands_of_one_navigation_build_the_index_once() {
    let f = fixture();
    let warm = host(&f, true);
    let handle = derive_ref_handle(f.block);

    block_on(resolve_embeds(&warm, vec![handle])).expect("embeds");
    assert_eq!(last_refresh(&warm), None, "the first read builds");

    block_on(resolve_page_embeds(&warm, vec!["Infra".into()])).expect("pages");
    block_on(search_blocks(&warm, "relay".into())).expect("search");
    block_on(list_open_tasks(&warm)).expect("tasks");
    block_on(copy_block_ref(&warm, f.block.to_string())).expect("copy");
    let stats = last_refresh(&warm).expect("every later read reuses the index");
    assert_eq!(stats.patched, 0, "an unchanged disk parses no page");
    assert_eq!(stats.removed, 0);
}

/// The branch that does something stays cheap too: one page changed is
/// one page parsed, not a rebuild.
#[test]
fn a_change_on_one_page_parses_that_page_only() {
    let f = fixture();
    let warm = host(&f, true);
    block_on(list_open_tasks(&warm)).expect("tasks");
    {
        let mut guard = f.workspace.lock();
        let ws = guard.as_mut().expect("ws");
        let other = open_or_create_page(ws, &f.hlc, "relay", "Relay", PageKind::Page).expect("p");
        append_block(ws, &f.hlc, Some(other), Some("fresh")).expect("b");
        apply_page_md_with_sidecar(ws, &f.root, other).expect("project");
    }
    block_on(search_blocks(&warm, "fresh".into())).expect("search");
    let stats = last_refresh(&warm).expect("reused, not rebuilt");
    assert_eq!(stats.patched, 1);
}

/// `copy_block_ref` right after typing: the commit only queued the
/// projection, so the index must wait for it or the block the user is
/// looking at has "no ref handle yet".
#[test]
fn a_block_queued_for_projection_is_found_by_the_next_read() {
    let f = fixture();
    let mut warm = host(&f, true);
    warm.writer = Some(ProjectionWriter::spawn(
        f.workspace.clone(),
        f.root.clone(),
        |_| {},
    ));
    block_on(list_open_tasks(&warm)).expect("warm the slot");

    let typed = {
        let mut guard = f.workspace.lock();
        let ws = guard.as_mut().expect("ws");
        append_block(ws, &f.hlc, Some(f.page), Some("just typed")).expect("b")
    };
    warm.writer.as_ref().expect("writer").queue(f.page);

    let copied = block_on(copy_block_ref(&warm, typed.to_string()));
    assert_eq!(
        copied.as_deref(),
        Ok(format!("(({}))", derive_ref_handle(typed)).as_str())
    );
}

/// A workspace switch is a different root, and a different root is a
/// rebuild: the old graph's blocks must not answer for the new one.
#[test]
fn a_different_root_rebuilds_instead_of_answering_from_the_old_one() {
    let a = fixture();
    let b = fixture();
    let slot = DiskIndexSlot::default();
    let handle_a = derive_ref_handle(a.block);

    let found = with_disk_index(Some(&slot), None, &a.root, |i| {
        i.resolve_block_ref(&handle_a).is_some()
    });
    assert!(found);
    let found = with_disk_index(Some(&slot), None, &b.root, |i| {
        i.resolve_block_ref(&handle_a).is_some()
    });
    assert!(!found, "root B's index holds none of root A's blocks");
    assert_eq!(
        slot.lock().as_ref().map(|c| c.root().to_path_buf()),
        Some(b.root.clone())
    );
}
