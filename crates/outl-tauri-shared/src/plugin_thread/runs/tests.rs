//! The re-projection pass: which pages it writes and when it stops.

use outl_actions::{append_block, open_or_create_page, PageKind};
use outl_core::hlc::HlcGenerator;
use outl_core::id::ActorId;
use tempfile::TempDir;

use super::*;

struct Fixture {
    dir: TempDir,
    slot: Slot,
    one: NodeId,
    two: NodeId,
    hlc: HlcGenerator,
}

fn fixture() -> Fixture {
    let dir = TempDir::new().unwrap();
    std::fs::create_dir_all(dir.path().join("ops")).unwrap();
    std::fs::create_dir_all(dir.path().join("pages")).unwrap();
    let actor = ActorId::new();
    let hlc = HlcGenerator::new(actor);
    let storage = outl_core::storage::JsonlStorage::open(dir.path().join("ops"), actor).unwrap();
    let mut ws =
        Workspace::open_with_storage(actor, Box::new(storage), Some(dir.path().to_path_buf()))
            .unwrap();
    let one = open_or_create_page(&mut ws, &hlc, "one", "One", PageKind::Page).unwrap();
    append_block(&mut ws, &hlc, Some(one), Some("a")).unwrap();
    let two = open_or_create_page(&mut ws, &hlc, "two", "Two", PageKind::Page).unwrap();
    append_block(&mut ws, &hlc, Some(two), Some("b")).unwrap();
    Fixture {
        dir,
        slot: Arc::new(Mutex::new(Some(ws))),
        one,
        two,
        hlc,
    }
}

fn md(f: &Fixture, slug: &str) -> PathBuf {
    f.dir.path().join("pages").join(format!("{slug}.md"))
}

fn root_of(f: &Fixture) -> Option<PathBuf> {
    f.slot.lock().as_ref().unwrap().root.clone()
}

#[test]
fn only_the_listed_pages_are_written() {
    let f = fixture();

    let failures = reproject(&f.slot, &f.dir.path().to_path_buf(), root_of(&f), &[f.one]);

    assert!(failures.is_empty());
    assert!(md(&f, "one").exists());
    assert!(!md(&f, "two").exists());
}

#[test]
fn a_page_deleted_since_the_run_is_skipped() {
    let f = fixture();
    {
        let mut guard = f.slot.lock();
        outl_actions::page::delete(guard.as_mut().unwrap(), &f.hlc, "two").unwrap();
    }

    let failures = reproject(
        &f.slot,
        &f.dir.path().to_path_buf(),
        root_of(&f),
        &[f.two, f.one],
    );

    assert!(failures.is_empty(), "a deleted page is not a failure");
    assert!(!md(&f, "two").exists(), "a deleted page is not rewritten");
    assert!(md(&f, "one").exists(), "the rest of the pass carries on");
}

#[test]
fn the_pass_stops_when_the_workspace_is_no_longer_the_one_the_run_applied_to() {
    let f = fixture();
    let applied_root = Some(PathBuf::from("/some/other/workspace"));

    let failures = reproject(
        &f.slot,
        &f.dir.path().to_path_buf(),
        applied_root,
        &[f.one, f.two],
    );

    assert!(failures.is_empty());
    assert!(!md(&f, "one").exists());
    assert!(!md(&f, "two").exists());
}

#[test]
fn a_closed_workspace_ends_the_pass_quietly() {
    let f = fixture();
    let root = root_of(&f);
    *f.slot.lock() = None;

    let failures = reproject(&f.slot, &f.dir.path().to_path_buf(), root, &[f.one]);

    assert!(failures.is_empty());
    assert!(!md(&f, "one").exists());
}
