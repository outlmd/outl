//! An imported `.md` attachment lands as `assets/<sha>.md`, and no part
//! of the workspace may read it as a page.
//!
//! Every page walker is rooted at `pages/` and `journals/`, so a file
//! under `assets/` is out of reach by construction. This pins that for
//! the walkers an `outl-actions` test can reach, with a real page beside
//! the asset as the control: each assertion has to see the page and miss
//! the asset, or it proves nothing.

use std::fs;
use std::path::Path;

use outl_actions::asset::import_asset_bytes;
use outl_actions::desync::scan_for_desynced_projections;
use outl_actions::export_md::export_markdown;
use outl_actions::sync::SyncEngine;
use outl_core::id::ActorId;
use outl_core::workspace::Workspace;
use outl_md::index::WorkspaceIndex;
use outl_md::index_cache::DiskIndexCache;

const ATTACHMENT: &[u8] = b"- an attached note\n  - with a child\n";

/// A workspace holding one real (hand-written, so orphaned) page and one
/// imported `.md` asset. Returns the asset's file name.
fn workspace_with_md_asset(root: &Path) -> String {
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::write(root.join("pages/real.md"), "- a real page\n").unwrap();

    let asset = import_asset_bytes(root, ATTACHMENT, "md", "notes.md", 0).unwrap();
    assert!(asset.rel_path.starts_with("assets/") && asset.rel_path.ends_with(".md"));
    assert!(root.join(&asset.rel_path).is_file());
    assert!(
        !asset.is_image && asset.markdown.starts_with("[notes.md]("),
        "a markdown attachment is a plain link, not an embed"
    );
    asset.rel_path
}

#[test]
fn the_page_index_does_not_see_an_md_asset() {
    let dir = tempfile::tempdir().unwrap();
    workspace_with_md_asset(dir.path());

    let index = WorkspaceIndex::build(dir.path());

    let slugs: Vec<_> = index.pages().map(|p| p.slug.as_str()).collect();
    assert_eq!(slugs, ["real"]);
    assert_eq!(index.page_count(), 1);
}

#[test]
fn the_disk_index_cache_does_not_see_an_md_asset() {
    let dir = tempfile::tempdir().unwrap();
    workspace_with_md_asset(dir.path());

    let mut cache = DiskIndexCache::build(dir.path());
    let stats = cache.refresh();

    assert_eq!(
        stats.pages, 1,
        "page_files counts the page and not the asset"
    );
    assert_eq!(cache.index().page_count(), 1);
}

#[test]
fn the_orphan_scan_does_not_flag_an_md_asset() {
    let dir = tempfile::tempdir().unwrap();
    let rel = workspace_with_md_asset(dir.path());

    let orphans = SyncEngine::new(dir.path().to_path_buf(), ActorId::new()).scan_for_orphans();

    assert_eq!(orphans, [dir.path().join("pages/real.md")]);
    assert!(!orphans.contains(&dir.path().join(rel)));
}

#[test]
fn the_desync_scan_does_not_flag_an_md_asset() {
    let dir = tempfile::tempdir().unwrap();
    let rel = workspace_with_md_asset(dir.path());
    let ws = Workspace::open_in_memory(ActorId::new()).unwrap();

    let desynced = scan_for_desynced_projections(&ws, dir.path());

    assert!(!desynced.contains(&dir.path().join(&rel)));
    assert!(
        !dir.path().join(rel).with_extension("outl").exists(),
        "importing an asset writes no sidecar"
    );
}

#[test]
fn markdown_export_counts_an_md_asset_as_an_asset() {
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let rel = workspace_with_md_asset(dir.path());

    let report = export_markdown(dir.path(), out.path(), "s").unwrap();

    assert_eq!(report.pages, 1, "only the real page is a page");
    assert_eq!(report.assets, 1);
    assert!(report.dir.join(&rel).is_file());
    assert!(!report
        .dir
        .join("pages")
        .join(rel.trim_start_matches("assets/"))
        .exists());
}
