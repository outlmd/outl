//! `o` on a backlink row has to make a block **the backlinks section
//! draws**, or the user is left typing into a block on a page they are
//! not reading.
//!
//! The reported bug: `o` on a citing row made the citing block's
//! sibling, which cites nothing, so no refetch of `page_backlinks` could
//! ever show it. The rule now lives in
//! `outl_actions::backlinks_create::RowLanding`; this file asks the
//! question end to end, through the command a GUI calls and then the
//! read the GUI refetches with:
//!
//! - `o` on a citing row (depth 0) comes back as the first child row
//!   under that citing row;
//! - a **folded** citing block is unfolded in the same gesture, or the
//!   GUIs (which honour the fold on a backlink row) would hide the block
//!   the user is about to type in;
//! - `O` on a citing row is still the sibling before it, the one case
//!   that is not drawn, so it must not appear in the reply either.
//!
//! Asked on a **warm** index, since that is the state the user is in
//! when they press `o` on a row they can see, and on both host shapes:
//! the synchronous fallback and the `ProjectionWriter` both clients ship.

use std::path::PathBuf;
use std::sync::Arc;

use outl_actions::{
    append_block, apply_page_md_with_sidecar, open_or_create_page, set_block_collapsed,
    BacklinkIndex, OutlineNode, PageKind, SyncTransport,
};
use outl_core::hlc::HlcGenerator;
use outl_core::id::{ActorId, NodeId};
use outl_core::workspace::Workspace;
use outl_exec::RuntimeRegistry;
use outl_tauri_shared::commands::backlink_edit::{create_backlink_sibling, BacklinkSide};
use outl_tauri_shared::commands::page::page_backlinks;
use outl_tauri_shared::helpers::parse_node_id;
use outl_tauri_shared::host::AppHost;
use outl_tauri_shared::state::BacklinksReply;
use outl_tauri_shared::ProjectionWriter;
use parking_lot::Mutex;
use tauri::async_runtime::block_on;
use tempfile::TempDir;

/// A host with the cached backlink-index slot a GUI client wires, and
/// optionally the `ProjectionWriter` both clients ship.
struct TestHost {
    workspace: Arc<Mutex<Option<Workspace>>>,
    hlc: HlcGenerator,
    root: PathBuf,
    registry: Arc<RuntimeRegistry>,
    backlinks: Arc<Mutex<Option<BacklinkIndex>>>,
    projection_writer: Option<ProjectionWriter>,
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
        self.projection_writer.as_ref()
    }
}

struct Fixture {
    _tmp: TempDir,
    host: TestHost,
    source: NodeId,
    citing: NodeId,
    old_child: NodeId,
}

#[derive(Clone, Copy)]
enum Writer {
    Inline,
    Background,
}

/// `notes` holds a citing block of `[[target]]` with one child, and a
/// trailing block, so "the citing block's first child", "the sibling
/// after it" and "the end of the page" are three different slots.
fn fixture(writer: Writer) -> Fixture {
    let tmp = TempDir::new().expect("tmp");
    let actor = ActorId::new();
    let hlc = HlcGenerator::new(actor);
    let mut ws = Workspace::open_in_memory(actor).expect("workspace");
    let target = open_or_create_page(&mut ws, &hlc, "target", "target", PageKind::Page).unwrap();
    let source = open_or_create_page(&mut ws, &hlc, "notes", "notes", PageKind::Page).unwrap();
    let citing = append_block(&mut ws, &hlc, Some(source), Some("cites [[target]]")).unwrap();
    let old_child = append_block(&mut ws, &hlc, Some(citing), Some("old child")).unwrap();
    append_block(&mut ws, &hlc, Some(source), Some("tail")).unwrap();
    apply_page_md_with_sidecar(&ws, tmp.path(), target).unwrap();
    apply_page_md_with_sidecar(&ws, tmp.path(), source).unwrap();

    let workspace = Arc::new(Mutex::new(Some(ws)));
    let projection_writer = match writer {
        Writer::Inline => None,
        Writer::Background => Some(ProjectionWriter::spawn(
            workspace.clone(),
            tmp.path().to_path_buf(),
            |_| {},
        )),
    };
    let host = TestHost {
        workspace,
        hlc,
        root: tmp.path().to_path_buf(),
        registry: Arc::new(RuntimeRegistry::new()),
        backlinks: Arc::new(Mutex::new(None)),
        projection_writer,
    };
    Fixture {
        _tmp: tmp,
        host,
        source,
        citing,
        old_child,
    }
}

fn backlinks(host: &TestHost) -> BacklinksReply {
    block_on(page_backlinks(host, "target".into())).expect("the target's backlinks")
}

/// Press `o` / `O` on the row showing `node` at `depth`, and return the
/// new block's id.
fn create(f: &Fixture, node: NodeId, side: BacklinkSide, depth: u32) -> NodeId {
    let reply =
        create_backlink_sibling(&f.host, f.source.to_string(), node.to_string(), side, depth)
            .unwrap_or_else(|e| panic!("{side:?} at depth {depth} on a live row: {e}"));
    // No `flush()` here on purpose: neither client flushes before its
    // refetch, so the next `page_backlinks` is asked while the `.md` write
    // may still be queued, which is the window the reported bug lived in.
    parse_node_id(&reply.new_id).expect("the reply carries the new block's id")
}

/// The single row citing `target`, which is `notes`' citing block.
fn citing_row(reply: &BacklinksReply) -> &OutlineNode {
    assert_eq!(reply.backlinks.len(), 1, "one block cites the target");
    &reply.backlinks[0].source_block
}

fn child_ids(node: &OutlineNode) -> Vec<String> {
    node.children.iter().map(|c| c.id.clone()).collect()
}

fn any_row_is(node: &OutlineNode, id: &str) -> bool {
    node.id == id || node.children.iter().any(|c| any_row_is(c, id))
}

fn below_a_citing_row_comes_back_as_its_first_child_row(writer: Writer) {
    let f = fixture(writer);
    let warm = backlinks(&f.host);
    assert_eq!(
        child_ids(citing_row(&warm)),
        vec![f.old_child.to_string()],
        "the fixture's row draws its one child"
    );

    let new = create(&f, f.citing, BacklinkSide::Below, 0);

    let reply = backlinks(&f.host);
    let row = citing_row(&reply);
    assert_eq!(row.id, f.citing.to_string());
    assert_eq!(
        child_ids(row),
        vec![new.to_string(), f.old_child.to_string()],
        "the new block is the row drawn directly under the reference"
    );
    assert!(row.children[0].text.is_empty(), "and it is empty");
}

#[test]
fn below_a_citing_row_is_drawn_as_its_first_child_on_the_inline_host() {
    below_a_citing_row_comes_back_as_its_first_child_row(Writer::Inline);
}

#[test]
fn below_a_citing_row_is_drawn_as_its_first_child_on_the_writer_host() {
    below_a_citing_row_comes_back_as_its_first_child_row(Writer::Background);
}

/// A folded row hides its children on both GUIs, so a child made under
/// it would be a block the user cannot see while typing into it.
#[test]
fn a_folded_citing_row_comes_back_unfolded_with_the_child() {
    let f = fixture(Writer::Background);
    {
        let mut guard = f.host.workspace.lock();
        let ws = guard.as_mut().unwrap();
        set_block_collapsed(ws, &f.host.hlc, f.citing, true).unwrap();
    }
    assert!(
        citing_row(&backlinks(&f.host)).collapsed,
        "the fixture starts folded, read back from the op log"
    );

    let new = create(&f, f.citing, BacklinkSide::Below, 0);

    let reply = backlinks(&f.host);
    let row = citing_row(&reply);
    assert!(!row.collapsed, "the fold is undone in the same gesture");
    assert_eq!(child_ids(row)[0], new.to_string());
}

/// `O` on a citing row is the one gesture whose block no row draws: there
/// is no row above a reference inside its own subtree. It stays the
/// sibling before the citing block, on the page, and out of the reply.
#[test]
fn above_a_citing_row_is_the_sibling_before_it_and_not_in_the_reply() {
    let f = fixture(Writer::Background);
    let _warm = backlinks(&f.host);

    let new = create(&f, f.citing, BacklinkSide::Above, 0);

    {
        let guard = f.host.workspace.lock();
        let ws = guard.as_ref().unwrap();
        let top: Vec<NodeId> = outl_actions::children_of(ws, f.source)
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(&top[..2], &[new, f.citing], "the sibling right before it");
    }
    let reply = backlinks(&f.host);
    assert!(
        !reply
            .backlinks
            .iter()
            .any(|b| any_row_is(&b.source_block, &new.to_string())),
        "a block that cites nothing is not drawn, which is why the client says where it went"
    );
}

/// On a child row (depth > 0) `o` is the outline's sibling, which is
/// inside the drawn subtree already.
#[test]
fn below_a_child_row_is_drawn_as_the_next_child_row() {
    let f = fixture(Writer::Background);
    let _warm = backlinks(&f.host);

    let new = create(&f, f.old_child, BacklinkSide::Below, 1);

    let reply = backlinks(&f.host);
    assert_eq!(
        child_ids(citing_row(&reply)),
        vec![f.old_child.to_string(), new.to_string()]
    );
}

/// A storage root that does not answer until it is opened, so the
/// `ProjectionWriter` (which asks for the root before it writes) is held
/// with its page queued. Deterministic: no sleep, no timing.
#[derive(Clone)]
struct HeldRoot {
    root: PathBuf,
    open: Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>,
}

impl HeldRoot {
    fn release(&self) {
        let (lock, cv) = &*self.open;
        *lock.lock().expect("the gate's lock") = true;
        cv.notify_all();
    }
}

impl outl_tauri_shared::host::StorageRootProvider for HeldRoot {
    fn current(&self) -> Option<PathBuf> {
        let (lock, cv) = &*self.open;
        let mut open = lock.lock().expect("the gate's lock");
        while !*open {
            open = cv.wait(open).expect("the gate's lock");
        }
        Some(self.root.clone())
    }
}

/// **The refetch the client sends straight after the reply sees the
/// block, even while the `.md` write is still queued.**
///
/// Both clients ship a `ProjectionWriter`, so the create's `.md` is
/// queued, and the client refetches `page_backlinks` the moment the reply
/// lands. The build reads disk, so it used to read the `.md` the writer
/// had not written yet; no op landed during the build, so the op-log
/// generation check let it be cached, and every later ask was served from
/// it: the new child never showed, and since a block the rule says is
/// drawn gets no notice, nothing said why.
///
/// The writer is held here (its storage root blocks until released), so
/// the refetch provably starts before the write. It must wait for it.
#[test]
fn a_refetch_that_outruns_the_writer_waits_for_it() {
    let mut f = fixture(Writer::Inline);
    let held = HeldRoot {
        root: f.host.root.clone(),
        open: Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new())),
    };
    f.host.projection_writer = Some(ProjectionWriter::spawn(
        f.host.workspace.clone(),
        held.clone(),
        |_| {},
    ));
    let _warm = backlinks(&f.host);

    let reply = create_backlink_sibling(
        &f.host,
        f.source.to_string(),
        f.citing.to_string(),
        BacklinkSide::Below,
        0,
    )
    .expect("a live citing row takes a child");

    let first = std::thread::scope(|scope| {
        let refetch = scope.spawn(|| backlinks(&f.host));
        // Give the refetch time to reach the barrier before the writer
        // may run. Not a timing assertion: the result is the same if the
        // release comes first, only the race goes unexercised.
        std::thread::sleep(std::time::Duration::from_millis(50));
        held.release();
        refetch.join().expect("the refetch thread")
    });
    assert_eq!(
        child_ids(citing_row(&first))[0],
        reply.new_id,
        "the first refetch after the reply draws the block made from the row"
    );
    assert_eq!(
        child_ids(citing_row(&backlinks(&f.host)))[0],
        reply.new_id,
        "and the index it cached keeps drawing it"
    );
}
