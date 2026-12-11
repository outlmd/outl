//! `DiskIndexCache`: a `WorkspaceIndex` kept warm across calls and
//! revalidated against the files on disk (issue #690).
//!
//! A perf fix owes three tests (root `CLAUDE.md`, invariant 15), and
//! they are the three groups here:
//!
//! - **Still right:** after any sequence of disk changes, a refreshed
//!   cache answers what a fresh `WorkspaceIndex::build` answers.
//! - **Still cheap:** a refresh with nothing changed parses no page,
//!   and a refresh after one edit parses that page only.
//! - **Cheap once** lives with the callers, in `outl-tauri-shared`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use outl_core::id::NodeId;
use outl_md::index::WorkspaceIndex;
use outl_md::index_cache::DiskIndexCache;
use outl_md::sidecar::{self, derive_ref_handle, file_hash, Sidecar, SidecarBlock};
use outl_md::write_atomic;
use tempfile::TempDir;

/// Write `rel` as a flat page of `blocks` plus the sidecar that names
/// them, the way the projection writer does: both atomically.
fn write_page(root: &Path, rel: &str, header: &str, blocks: &[(NodeId, &str)]) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().expect("page has a parent")).expect("mkdir");
    let mut md = header.to_string();
    for (_, text) in blocks {
        md.push_str("- ");
        md.push_str(text);
        md.push('\n');
    }
    write_atomic(&path, md.as_bytes()).expect("write md");
    let mut sc = Sidecar::new_for_page(NodeId::new(), &file_hash(&md));
    for (i, (id, text)) in blocks.iter().enumerate() {
        sc.blocks
            .push(SidecarBlock::from_text(*id, i + 1, 0, *text));
    }
    sidecar::write(&sidecar::sidecar_path_for(&path), &sc).expect("write sidecar");
}

fn remove_page(root: &Path, rel: &str) {
    let path = root.join(rel);
    fs::remove_file(sidecar::sidecar_path_for(&path)).expect("rm sidecar");
    fs::remove_file(path).expect("rm md");
}

/// Everything a caller can observe, in a comparable shape.
#[derive(Debug, PartialEq)]
struct Snapshot {
    pages: BTreeMap<String, (String, bool, Vec<String>)>,
    blocks: BTreeMap<String, (NodeId, String, String)>,
    titles: BTreeMap<String, String>,
}

fn snapshot(index: &WorkspaceIndex) -> Snapshot {
    let pages: BTreeMap<_, _> = index
        .pages()
        .map(|p| {
            (
                p.slug.clone(),
                (p.title.clone(), p.is_journal, p.aliases.clone()),
            )
        })
        .collect();
    let blocks = index
        .iter_blocks()
        .map(|b| {
            (
                b.ref_handle.clone(),
                (b.id, b.text.clone(), b.source_slug.clone()),
            )
        })
        .collect();
    let titles = pages
        .values()
        .flat_map(|(title, _, aliases)| std::iter::once(title).chain(aliases))
        .filter_map(|name| Some((name.clone(), index.by_title(name)?.slug.clone())))
        .collect();
    Snapshot {
        pages,
        blocks,
        titles,
    }
}

fn assert_matches_fresh_build(cache: &DiskIndexCache, root: &Path) {
    assert_eq!(
        snapshot(cache.index()),
        snapshot(&WorkspaceIndex::build(root)),
        "a refreshed cache must answer what a fresh build answers"
    );
}

#[test]
fn a_fresh_cache_is_a_full_build() {
    let dir = TempDir::new().expect("tempdir");
    let a = NodeId::new();
    write_page(
        dir.path(),
        "pages/alpha.md",
        "title:: Alpha\n\n",
        &[(a, "one")],
    );
    write_page(
        dir.path(),
        "journals/2026-12-11.md",
        "",
        &[(NodeId::new(), "day")],
    );

    let cache = DiskIndexCache::build(dir.path());

    assert_eq!(cache.root(), dir.path());
    assert_matches_fresh_build(&cache, dir.path());
    assert!(cache
        .index()
        .resolve_block_ref(&derive_ref_handle(a))
        .is_some());
}

#[test]
fn a_refresh_with_nothing_changed_parses_no_page() {
    let dir = TempDir::new().expect("tempdir");
    for i in 0..20 {
        write_page(
            dir.path(),
            &format!("pages/p{i}.md"),
            "",
            &[(NodeId::new(), "body")],
        );
    }
    let mut cache = DiskIndexCache::build(dir.path());

    let stats = cache.refresh();

    assert_eq!(stats.pages, 20, "every page is still checked");
    assert_eq!(stats.patched, 0, "an unchanged page is never re-read");
    assert_eq!(stats.removed, 0);
}

#[test]
fn a_refresh_after_one_edit_parses_that_page_only() {
    let dir = TempDir::new().expect("tempdir");
    let keep = NodeId::new();
    for i in 0..20 {
        write_page(
            dir.path(),
            &format!("pages/p{i}.md"),
            "",
            &[(NodeId::new(), "body")],
        );
    }
    write_page(dir.path(), "pages/edited.md", "", &[(keep, "before")]);
    let mut cache = DiskIndexCache::build(dir.path());

    let added = NodeId::new();
    write_page(
        dir.path(),
        "pages/edited.md",
        "",
        &[(keep, "after"), (added, "new block")],
    );
    let stats = cache.refresh();

    assert_eq!(stats.patched, 1);
    let index = cache.index();
    assert_eq!(
        index
            .resolve_block_ref(&derive_ref_handle(keep))
            .expect("kept block")
            .text,
        "after"
    );
    assert!(index.resolve_block_ref(&derive_ref_handle(added)).is_some());
    assert_matches_fresh_build(&cache, dir.path());
}

#[test]
fn a_deleted_page_leaves_with_its_blocks() {
    let dir = TempDir::new().expect("tempdir");
    let gone = NodeId::new();
    write_page(dir.path(), "pages/stays.md", "", &[(NodeId::new(), "x")]);
    write_page(
        dir.path(),
        "pages/goes.md",
        "title:: Goes\n\n",
        &[(gone, "bye")],
    );
    let mut cache = DiskIndexCache::build(dir.path());

    remove_page(dir.path(), "pages/goes.md");
    let stats = cache.refresh();

    assert_eq!(stats.removed, 1);
    assert_eq!(stats.patched, 0);
    assert!(cache.index().by_slug("goes").is_none());
    assert!(cache.index().by_title("Goes").is_none());
    assert!(cache
        .index()
        .resolve_block_ref(&derive_ref_handle(gone))
        .is_none());
    assert_matches_fresh_build(&cache, dir.path());
}

#[test]
fn a_new_page_citing_another_new_page_converges_with_a_fresh_build() {
    let dir = TempDir::new().expect("tempdir");
    write_page(dir.path(), "pages/old.md", "", &[(NodeId::new(), "old")]);
    let mut cache = DiskIndexCache::build(dir.path());

    // Two pages appear in one refresh, the citing one sorting first.
    let target = NodeId::new();
    let cite = format!("see (({}))", derive_ref_handle(target));
    write_page(
        dir.path(),
        "pages/a-citing.md",
        "",
        &[(NodeId::new(), &cite)],
    );
    write_page(
        dir.path(),
        "pages/z-target.md",
        "",
        &[(target, "the target")],
    );
    let stats = cache.refresh();

    assert_eq!(stats.patched, 2);
    assert_matches_fresh_build(&cache, dir.path());
    let refs = cache.index().block_refs_to(target);
    assert_eq!(refs.len(), 1, "the edge is recorded whatever the order");
    assert_eq!(refs[0].source_slug, "a-citing");
}

#[test]
fn title_and_alias_changes_replace_the_old_names() {
    let dir = TempDir::new().expect("tempdir");
    write_page(
        dir.path(),
        "pages/p.md",
        "title:: Before\nalias:: Old Name\n\n",
        &[(NodeId::new(), "x")],
    );
    let mut cache = DiskIndexCache::build(dir.path());

    write_page(
        dir.path(),
        "pages/p.md",
        "title:: After\nalias:: New Name\n\n",
        &[(NodeId::new(), "x")],
    );
    cache.refresh();

    assert!(cache.index().by_title("Before").is_none());
    assert!(cache.index().by_title("Old Name").is_none());
    assert_eq!(cache.index().by_title("New Name").expect("alias").slug, "p");
    assert_matches_fresh_build(&cache, dir.path());
}

#[test]
fn a_page_moved_into_journals_is_reindexed_as_a_journal() {
    let dir = TempDir::new().expect("tempdir");
    let id = NodeId::new();
    write_page(dir.path(), "pages/2026-12-11.md", "", &[(id, "x")]);
    let mut cache = DiskIndexCache::build(dir.path());
    assert!(
        !cache
            .index()
            .by_slug("2026-12-11")
            .expect("page")
            .is_journal
    );

    remove_page(dir.path(), "pages/2026-12-11.md");
    write_page(dir.path(), "journals/2026-12-11.md", "", &[(id, "x")]);
    cache.refresh();

    assert!(
        cache
            .index()
            .by_slug("2026-12-11")
            .expect("journal")
            .is_journal
    );
    assert!(cache
        .index()
        .resolve_block_ref(&derive_ref_handle(id))
        .is_some());
    assert_matches_fresh_build(&cache, dir.path());
}

#[test]
fn a_sidecar_only_change_is_picked_up() {
    let dir = TempDir::new().expect("tempdir");
    let before = NodeId::new();
    write_page(dir.path(), "pages/p.md", "", &[(before, "same text")]);
    let mut cache = DiskIndexCache::build(dir.path());

    // Same `.md` bytes, new ids: what reconcile does when it re-ids a block.
    let after = NodeId::new();
    write_page(dir.path(), "pages/p.md", "", &[(after, "same text")]);
    let stats = cache.refresh();

    assert_eq!(stats.patched, 1);
    assert!(cache
        .index()
        .resolve_block_ref(&derive_ref_handle(before))
        .is_none());
    assert!(cache
        .index()
        .resolve_block_ref(&derive_ref_handle(after))
        .is_some());
}

/// `TODO` → `DONE` keeps the length, and a coarse mtime can keep the
/// timestamp: the rewrite has to be seen anyway. Every writer publishes
/// by rename, so the file is a new inode.
#[cfg(unix)]
#[test]
fn a_same_length_rewrite_in_the_same_instant_is_picked_up() {
    let dir = TempDir::new().expect("tempdir");
    let id = NodeId::new();
    write_page(dir.path(), "pages/p.md", "", &[(id, "TODO ship")]);
    let mut cache = DiskIndexCache::build(dir.path());

    write_page(dir.path(), "pages/p.md", "", &[(id, "DONE ship")]);
    cache.refresh();

    assert_eq!(
        cache
            .index()
            .resolve_block_ref(&derive_ref_handle(id))
            .expect("block")
            .text,
        "DONE ship"
    );
}

#[test]
fn a_page_without_a_sidecar_is_indexed_like_a_fresh_build_does() {
    let dir = TempDir::new().expect("tempdir");
    fs::create_dir_all(dir.path().join("pages")).expect("mkdir");
    let mut cache = DiskIndexCache::build(dir.path());

    fs::write(
        dir.path().join("pages/bare.md"),
        "title:: Bare\n\n- hello\n",
    )
    .expect("write");
    let stats = cache.refresh();

    assert_eq!(stats.patched, 1);
    assert_eq!(cache.index().by_title("Bare").expect("page").slug, "bare");
    assert_matches_fresh_build(&cache, dir.path());
}

#[test]
fn dotfiles_and_non_markdown_files_are_ignored_like_a_fresh_build_does() {
    let dir = TempDir::new().expect("tempdir");
    write_page(dir.path(), "pages/real.md", "", &[(NodeId::new(), "x")]);
    let mut cache = DiskIndexCache::build(dir.path());

    fs::write(dir.path().join("pages/.hidden.md"), "- no\n").expect("write");
    fs::write(dir.path().join("pages/notes.txt"), "- no\n").expect("write");
    let stats = cache.refresh();

    assert_eq!(stats.pages, 1);
    assert_eq!(stats.patched, 0);
    assert_matches_fresh_build(&cache, dir.path());
}

/// 58 slugs of a real graph live in both `pages/` and `journals/`. A
/// build indexes both files under the one slug; a refresh that re-read
/// only the file that changed would forget the other one's blocks.
#[test]
fn a_slug_held_by_a_page_and_a_journal_keeps_both_files_blocks() {
    let dir = TempDir::new().expect("tempdir");
    let in_page = NodeId::new();
    let in_journal = NodeId::new();
    write_page(
        dir.path(),
        "pages/2024-06-24.md",
        "title:: Old Page\n\n",
        &[(in_page, "p")],
    );
    write_page(
        dir.path(),
        "journals/2024-06-24.md",
        "",
        &[(in_journal, "j")],
    );
    let mut cache = DiskIndexCache::build(dir.path());
    assert_matches_fresh_build(&cache, dir.path());

    write_page(
        dir.path(),
        "pages/2024-06-24.md",
        "title:: Old Page\n\n",
        &[(in_page, "p2")],
    );
    let stats = cache.refresh();

    assert_eq!(stats.patched, 2, "both files of the slug are read back");
    assert!(cache
        .index()
        .resolve_block_ref(&derive_ref_handle(in_journal))
        .is_some());
    assert_matches_fresh_build(&cache, dir.path());

    remove_page(dir.path(), "journals/2024-06-24.md");
    cache.refresh();
    assert!(cache
        .index()
        .resolve_block_ref(&derive_ref_handle(in_page))
        .is_some());
    assert!(cache
        .index()
        .resolve_block_ref(&derive_ref_handle(in_journal))
        .is_none());
    assert_matches_fresh_build(&cache, dir.path());
}

/// Make `rel` unreadable for the duration of `f`, without touching its
/// length, mtime or inode: exactly the stamp a passing `EIO` or an
/// iCloud placeholder leaves behind. Returns `false` when the process
/// can read it anyway (root), so the caller skips rather than lies.
#[cfg(unix)]
fn while_unreadable(root: &Path, rel: &str, f: impl FnOnce()) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let path = root.join(rel);
    let before = std::fs::metadata(&path).expect("stat").permissions();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).expect("chmod");
    let blocked = std::fs::read(&path).is_err();
    if blocked {
        f();
    }
    std::fs::set_permissions(&path, before).expect("chmod back");
    blocked
}

/// A page whose `.md` fails to read once must come back on the next
/// refresh, even though nothing about its stamp moved. Recording the
/// stamp over the failed read kept it out of every search, embed and
/// task list until the file happened to be rewritten.
#[cfg(unix)]
#[test]
fn a_page_that_failed_to_read_is_read_again_once_it_can_be() {
    let dir = TempDir::new().expect("tempdir");
    let id = NodeId::new();
    write_page(dir.path(), "pages/a.md", "", &[(id, "first")]);
    let mut cache = DiskIndexCache::build(dir.path());

    write_page(dir.path(), "pages/a.md", "", &[(id, "second")]);
    let ran = while_unreadable(dir.path(), "pages/a.md", || {
        let stats = cache.refresh();
        assert_eq!(stats.unread, 1);
        assert!(cache
            .index()
            .resolve_block_ref(&derive_ref_handle(id))
            .is_none());
    });
    if !ran {
        return;
    }
    cache.refresh();
    let entry = cache
        .index()
        .resolve_block_ref(&derive_ref_handle(id))
        .expect("the page is back once it reads");
    assert_eq!(entry.text, "second");
    assert_matches_fresh_build(&cache, dir.path());
}

/// The sidecar half: an unreadable sidecar indexes the page without
/// blocks (like a build), and must not stay that way once it reads.
#[cfg(unix)]
#[test]
fn a_sidecar_that_failed_to_read_is_read_again_once_it_can_be() {
    let dir = TempDir::new().expect("tempdir");
    let id = NodeId::new();
    write_page(dir.path(), "pages/a.md", "", &[(id, "first")]);
    let mut cache = DiskIndexCache::build(dir.path());

    write_page(dir.path(), "pages/a.md", "", &[(id, "second")]);
    let ran = while_unreadable(dir.path(), "pages/a.outl", || {
        let stats = cache.refresh();
        assert_eq!(stats.unread, 1);
        assert!(cache
            .index()
            .resolve_block_ref(&derive_ref_handle(id))
            .is_none());
    });
    if !ran {
        return;
    }
    cache.refresh();
    assert!(cache
        .index()
        .resolve_block_ref(&derive_ref_handle(id))
        .is_some());
    assert_matches_fresh_build(&cache, dir.path());
}

/// A first build that hits an unreadable file retries it too: `build`
/// is a refresh from nothing, so it cannot record what it did not read.
#[cfg(unix)]
#[test]
fn a_page_unreadable_during_the_first_build_is_read_on_the_next_refresh() {
    let dir = TempDir::new().expect("tempdir");
    let id = NodeId::new();
    write_page(dir.path(), "pages/a.md", "", &[(id, "only")]);
    let mut cache = None;
    if !while_unreadable(dir.path(), "pages/a.md", || {
        cache = Some(DiskIndexCache::build(dir.path()));
    }) {
        return;
    }
    let mut cache = cache.expect("built");
    assert!(cache
        .index()
        .resolve_block_ref(&derive_ref_handle(id))
        .is_none());
    cache.refresh();
    assert!(cache
        .index()
        .resolve_block_ref(&derive_ref_handle(id))
        .is_some());
}

/// A file that is not UTF-8 fails the same way every time: it is
/// recorded like any other, so it costs no re-read per call.
#[test]
fn a_page_that_is_not_utf8_is_not_retried_on_every_refresh() {
    let dir = TempDir::new().expect("tempdir");
    std::fs::create_dir_all(dir.path().join("pages")).expect("mkdir");
    std::fs::write(dir.path().join("pages/latin1.md"), b"- caf\xE9\n").expect("write");
    let mut cache = DiskIndexCache::build(dir.path());
    let stats = cache.refresh();
    assert_eq!((stats.patched, stats.unread), (0, 0));
    assert_matches_fresh_build(&cache, dir.path());
}
