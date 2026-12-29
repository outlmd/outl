//! What the page-open sweep (`run_auto_run_blocks`) owes the page it runs on.
//!
//! It runs without a tap, on every page open, so the user may well be
//! typing while it works. Three facts keep that safe:
//!
//! - it runs against the tree, not against a `.md` whose projection is
//!   still queued. The run reconciles that file back into the op log, so a
//!   stale one would undo the edit it was missing;
//! - the workspace index is read **before** the workspace lock is taken, off
//!   the host's shared slot, so a commit never waits on a workspace-wide read;
//! - a page with no such block reads no index at all.
//!
//! The runtime is a probe registered as `query`, because `outl-exec`'s
//! features are the client's choice and this crate enables none.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use outl_actions::{
    append_block, apply_page_md_with_sidecar, edit_text, open_or_create_page, PageKind,
    SyncTransport,
};
use outl_core::hlc::HlcGenerator;
use outl_core::id::{ActorId, NodeId};
use outl_core::workspace::Workspace;
use outl_exec::{
    ExecContext, ExecError, ExecOutput, ExitStatus, OutputFormat, Runtime, RuntimeRegistry,
};
use outl_tauri_shared::commands::exec::run_auto_run_blocks;
use outl_tauri_shared::disk_index::DiskIndexSlot;
use outl_tauri_shared::host::AppHost;
use outl_tauri_shared::ProjectionWriter;
use parking_lot::Mutex;
use tauri::async_runtime::block_on;
use tempfile::TempDir;

/// Answers with the number of blocks its injected index holds, so a run
/// that was handed none is visible in the result.
struct ProbeQuery;

impl Runtime for ProbeQuery {
    fn language(&self) -> &'static str {
        "query"
    }
    fn execute(&self, _source: &str, ctx: &ExecContext<'_>) -> Result<ExecOutput, ExecError> {
        let index = ctx
            .index
            .ok_or_else(|| ExecError::Language("no index injected".into()))?;
        Ok(ExecOutput {
            stdout: format!("indexed:{}", index.by_slug("notes").is_some()),
            stderr: String::new(),
            duration: Duration::ZERO,
            exit: ExitStatus::Ok,
            format: OutputFormat::Embeds,
        })
    }
    fn auto_run(&self) -> bool {
        true
    }
    fn needs_workspace_index(&self) -> bool {
        true
    }
}

struct TestHost {
    workspace: Arc<Mutex<Option<Workspace>>>,
    hlc: HlcGenerator,
    root: PathBuf,
    registry: Arc<RuntimeRegistry>,
    slot: Arc<DiskIndexSlot>,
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
        Some(self.slot.clone())
    }
    fn projection_writer(&self) -> Option<&ProjectionWriter> {
        self.writer.as_ref()
    }
}

/// A `notes` page: one plain block, then whatever `fence` says.
fn fixture(fence: &str) -> (TempDir, TestHost, NodeId, NodeId) {
    let tmp = TempDir::new().expect("tmp");
    let actor = ActorId::new();
    let hlc = HlcGenerator::new(actor);
    let mut ws = Workspace::open_in_memory(actor).expect("workspace");
    let page = open_or_create_page(&mut ws, &hlc, "notes", "notes", PageKind::Page).expect("page");
    let plain = append_block(&mut ws, &hlc, Some(page), Some("before")).expect("plain");
    append_block(&mut ws, &hlc, Some(page), Some(fence)).expect("fence");
    apply_page_md_with_sidecar(&ws, tmp.path(), page).expect("project");

    let mut registry = RuntimeRegistry::new();
    registry.register(ProbeQuery);
    let host = TestHost {
        workspace: Arc::new(Mutex::new(Some(ws))),
        hlc,
        root: tmp.path().to_path_buf(),
        registry: Arc::new(registry),
        slot: Default::default(),
        writer: None,
    };
    (tmp, host, page, plain)
}

const QUERY: &str = "```query\nstatus: todo\n```";

fn text_of(host: &TestHost, block: NodeId) -> Option<String> {
    host.workspace
        .lock()
        .as_ref()
        .and_then(|ws| ws.block_text(block))
}

#[test]
fn the_sweep_writes_the_result_under_the_query() {
    let (_tmp, host, page, _) = fixture(QUERY);

    let reply = block_on(run_auto_run_blocks(&host, page.to_string())).expect("sweep");

    assert_eq!(reply.ran, 1);
    let result = &reply.view.outline[1].children[0];
    assert!(result.text.contains("(1 blocks)"), "got {:?}", result.text);
    assert_eq!(result.children[0].text, "indexed:true");
}

/// The commit is in the op log and its `.md` is not written yet: what a
/// GUI edit looks like for the moment before the projection worker runs.
#[test]
fn an_edit_still_waiting_for_its_projection_survives_the_sweep() {
    let (_tmp, host, page, plain) = fixture(QUERY);
    {
        let mut guard = host.workspace.lock();
        let ws = guard.as_mut().expect("open");
        edit_text(ws, &host.hlc, plain, "after").expect("edit");
    }

    block_on(run_auto_run_blocks(&host, page.to_string())).expect("sweep");

    assert_eq!(text_of(&host, plain).as_deref(), Some("after"));
}

#[test]
fn the_sweep_reads_the_shared_index() {
    let (_tmp, host, page, _) = fixture(QUERY);

    block_on(run_auto_run_blocks(&host, page.to_string())).expect("sweep");

    assert!(
        host.slot.lock().is_some(),
        "the sweep built a private index instead of using the host's"
    );
}

/// Reading the index waits for queued projections, and the worker needs the
/// workspace lock to write them. So a sweep that read the index while
/// holding that lock would never come back, which is what this catches.
#[test]
fn the_index_is_read_without_the_workspace_lock() {
    let (_tmp, mut host, page, _) = fixture(QUERY);
    let writer = ProjectionWriter::spawn(host.workspace.clone(), host.root.clone(), |_| {});
    writer.queue(page);
    host.writer = Some(writer);

    let (done, finished) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let reply = block_on(run_auto_run_blocks(&host, page.to_string()));
        let _ = done.send(reply.map(|r| r.ran));
    });

    let ran = finished
        .recv_timeout(Duration::from_secs(20))
        .expect("the sweep deadlocked on the projection worker");
    assert_eq!(ran, Ok(1));
}

#[test]
fn a_page_without_a_query_reads_no_index() {
    let (_tmp, host, page, _) = fixture("just text");

    let reply = block_on(run_auto_run_blocks(&host, page.to_string())).expect("sweep");

    assert_eq!(reply.ran, 0);
    assert!(host.slot.lock().is_none());
}

/// Read as text because Cargo unifies features: in a workspace build the
/// desktop turns `lang-query` on for everyone, so a registry assertion
/// passes while the phone ships without it (issue #783).
#[test]
fn the_mobile_build_ships_the_query_runtime() {
    let manifest =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../outl-mobile/src-tauri/Cargo.toml");
    let text = std::fs::read_to_string(&manifest).expect("mobile manifest");
    let start = text.find("\noutl-exec = {").expect("outl-exec dependency");
    let dep = &text[start..start + text[start..].find('}').expect("closed table")];
    assert!(
        dep.contains("\"lang-query\""),
        "outl-mobile must enable `lang-query`, got: {dep}"
    );
}
