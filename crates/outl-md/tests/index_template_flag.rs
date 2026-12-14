//! `PageEntry::is_template`: a non-empty `template::` page property,
//! computed when a page is read, so a build, a patch and a cache
//! refresh all agree.

use std::fs;
use std::path::Path;

use outl_core::id::NodeId;
use outl_md::index::WorkspaceIndex;
use outl_md::index_cache::DiskIndexCache;
use outl_md::parse::parse;
use outl_md::sidecar::{self, file_hash, Sidecar, SidecarBlock};
use outl_md::write_atomic;
use tempfile::TempDir;

fn write_page(root: &Path, rel: &str, header: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    let md = format!("{header}- TODO q\n");
    write_atomic(&path, md.as_bytes()).expect("write md");
    let mut sc = Sidecar::new_for_page(NodeId::new(), &file_hash(&md));
    sc.blocks
        .push(SidecarBlock::from_text(NodeId::new(), 1, 0, "TODO q"));
    sidecar::write(&sidecar::sidecar_path_for(&path), &sc).expect("write sidecar");
}

#[test]
fn build_and_patch_follow_a_non_empty_template_property() {
    let dir = TempDir::new().expect("tempdir");
    write_page(dir.path(), "pages/t.md", "template:: entrevista\n\n");
    write_page(dir.path(), "pages/blank.md", "template::   \n\n");
    write_page(dir.path(), "pages/plain.md", "title:: Plain\n\n");
    let mut idx = WorkspaceIndex::build(dir.path());
    assert!(idx.by_slug("t").unwrap().is_template);
    assert!(!idx.by_slug("blank").unwrap().is_template);
    assert!(!idx.by_slug("plain").unwrap().is_template);

    idx.patch_page(
        &dir.path().join("pages/plain.md"),
        &parse("template:: x\n\n- a\n"),
    );
    assert!(idx.by_slug("plain").unwrap().is_template);
    idx.patch_page(&dir.path().join("pages/t.md"), &parse("title:: T\n\n- a\n"));
    assert!(!idx.by_slug("t").unwrap().is_template);
}

#[test]
fn a_cache_refresh_picks_up_a_page_that_gains_template() {
    let dir = TempDir::new().expect("tempdir");
    write_page(dir.path(), "pages/notes.md", "title:: Notes\n\n");
    let mut cache = DiskIndexCache::build(dir.path());
    assert!(!cache.index().by_slug("notes").unwrap().is_template);

    write_page(
        dir.path(),
        "pages/notes.md",
        "title:: Notes\ntemplate:: notes-template\n\n",
    );
    cache.refresh();
    assert!(cache.index().by_slug("notes").unwrap().is_template);
}
