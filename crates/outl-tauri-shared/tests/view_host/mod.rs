//! The host the synced-view tests share: an in-memory workspace with a
//! recording transport, the backlinks index slot, and the helpers that ask
//! the real commands. Each test binary uses a different slice of it.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use outl_actions::{
    append_block, apply_page_md_with_sidecar, find_by_slug, list_pages, open_or_create_page,
    BacklinkFilter, BacklinkFilterFacet, BacklinkIndex, PageKind, SyncTransport,
};
use outl_core::hlc::{Hlc, HlcGenerator};
use outl_core::id::{ActorId, NodeId};
use outl_core::workspace::Workspace;
use outl_exec::RuntimeRegistry;
use outl_tauri_shared::commands::backlink_filter::set_backlinks_filter;
use outl_tauri_shared::commands::page::page_backlinks;
use outl_tauri_shared::host::AppHost;
use outl_tauri_shared::state::BacklinksReply;
use outl_tauri_shared::ProjectionWriter;
use parking_lot::Mutex;
use tauri::async_runtime::block_on;
use tempfile::TempDir;

pub struct TestHost {
    pub workspace: Arc<Mutex<Option<Workspace>>>,
    pub hlc: HlcGenerator,
    pub root: PathBuf,
    pub registry: Arc<RuntimeRegistry>,
    pub backlinks: Arc<Mutex<Option<BacklinkIndex>>>,
    pub transport: Option<Arc<Recorder>>,
}

/// A transport that remembers each announce, and whether the backlinks
/// index was still cold when it arrived.
pub struct Recorder {
    pub index: Arc<Mutex<Option<BacklinkIndex>>>,
    pub announces: Mutex<Vec<(String, bool)>>,
}

impl SyncTransport for Recorder {
    fn start(&self, _: PathBuf, _: ActorId, _: std::sync::mpsc::Sender<()>) {}
    fn announce_local_ops(&self, workspace_id: &str, _: Hlc) {
        let cold = self.index.lock().is_none();
        self.announces.lock().push((workspace_id.to_string(), cold));
    }
    fn shutdown(&self) {}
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
        self.transport.clone().map(|t| t as Arc<dyn SyncTransport>)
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
}

/// Re-project every live page and drop the cached index, the two things
/// a commit does before the next `page_backlinks`.
pub fn reproject(host: &TestHost) {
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
pub fn host_with(extra: impl FnOnce(&mut Workspace, &HlcGenerator, NodeId)) -> (TempDir, TestHost) {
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

    let backlinks = Arc::new(Mutex::new(None));
    let host = TestHost {
        workspace: Arc::new(Mutex::new(Some(ws))),
        hlc,
        root,
        registry: Arc::new(RuntimeRegistry::new()),
        transport: Some(Arc::new(Recorder {
            index: backlinks.clone(),
            announces: Mutex::new(Vec::new()),
        })),
        backlinks,
    };
    reproject(&host);
    (tmp, host)
}

pub fn host() -> (TempDir, TestHost) {
    host_with(|_, _, _| {})
}

pub fn page_clause(slug: &str, exclude: bool) -> BacklinkFilter {
    BacklinkFilter {
        clauses: vec![outl_actions::BacklinkFilterClause {
            facet: BacklinkFilterFacet::page(slug, "", None).expect("a valid slug"),
            exclude,
        }],
    }
}

pub fn text_clause(raw: &str, exclude: bool) -> BacklinkFilter {
    BacklinkFilter {
        clauses: vec![outl_actions::BacklinkFilterClause {
            facet: BacklinkFilterFacet::text(raw).expect("a word"),
            exclude,
        }],
    }
}

pub fn ids(reply: &BacklinksReply) -> Vec<String> {
    let mut v: Vec<_> = reply.backlinks.iter().map(|b| b.block_id.clone()).collect();
    v.sort();
    v
}

/// What a client does: edit the filter it was shown (`base`, the reply's
/// relabelled `backlinks_filter`) into `filter`.
pub fn set(host: &TestHost, slug: &str, filter: BacklinkFilter) -> BacklinksReply {
    let base = get(host, slug).backlinks_filter;
    set_from(host, slug, base, filter).expect("set")
}

pub fn set_from(
    host: &TestHost,
    slug: &str,
    base: BacklinkFilter,
    filter: BacklinkFilter,
) -> Result<BacklinksReply, String> {
    block_on(set_backlinks_filter(host, slug.into(), base, filter))
}

pub fn announces(host: &TestHost) -> Vec<(String, bool)> {
    host.transport
        .as_ref()
        .expect("recorder")
        .announces
        .lock()
        .clone()
}

pub fn page_id(host: &TestHost, slug: &str) -> NodeId {
    let guard = host.workspace.lock();
    find_by_slug(guard.as_ref().expect("workspace"), slug).expect("page")
}

pub fn get(host: &TestHost, slug: &str) -> BacklinksReply {
    block_on(page_backlinks(host, slug.into())).expect("page_backlinks")
}

pub fn nodes(forest: &[outl_actions::OutlineNode]) -> usize {
    forest.iter().map(|n| 1 + nodes(&n.children)).sum()
}

pub fn kids_shipped(reply: &BacklinksReply, word: &str) -> usize {
    reply
        .backlinks
        .iter()
        .filter(|b| b.source_block.text.contains(word))
        .map(|b| nodes(&b.source_block.children))
        .sum()
}

// ---------------------------------------------------------------------
// Cheap once (source census).
// ---------------------------------------------------------------------

pub fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root is two levels above this crate")
}

pub fn production(file: &str) -> String {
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

pub fn count(src: &str, needle: &str) -> usize {
    src.lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .map(|l| l.matches(needle).count())
        .sum()
}
