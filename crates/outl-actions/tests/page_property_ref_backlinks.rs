//! A `[[page]]` inside a **page-level** property is a backlink of that page,
//! attributed to the page that owns the property. Asserted on the workspace
//! builder, the from-disk builder and the single-page reindex.

use std::path::Path;

use outl_actions::{
    append_block, apply_page_md_with_sidecar, build_backlink_index, build_backlink_index_from_disk,
    build_backlink_index_from_disk_with_unlinked, find_by_slug, list_pages, open_or_create_page,
    page_meta, set_property, Backlink, PageKind, PageMeta,
};
use outl_core::hlc::HlcGenerator;
use outl_core::id::ActorId;
use outl_core::property::PropValue;
use outl_core::workspace::Workspace;
use tempfile::TempDir;

/// `AuthorName`, `os` and a `book` page carrying `props` and `blocks`.
fn workspace_with(
    root: &Path,
    props: &[(&str, &str)],
    blocks: &[&str],
) -> (Workspace, Vec<PageMeta>) {
    let actor = ActorId::new();
    let hlc = HlcGenerator::new(actor);
    let mut w = Workspace::open_in_memory(actor).unwrap();
    for (slug, title) in [("authorname", "AuthorName"), ("os", "os")] {
        open_or_create_page(&mut w, &hlc, slug, title, PageKind::Page).unwrap();
    }
    let book = open_or_create_page(&mut w, &hlc, "book", "Book", PageKind::Page).unwrap();
    for (k, v) in props {
        set_property(&mut w, &hlc, book, k, Some(PropValue::Text((*v).into()))).unwrap();
    }
    for text in blocks {
        append_block(&mut w, &hlc, Some(book), Some(text)).unwrap();
    }
    for meta in list_pages(&w) {
        let id = find_by_slug(&w, &meta.slug).unwrap();
        apply_page_md_with_sidecar(&w, root, id).unwrap();
    }
    let metas = list_pages(&w);
    (w, metas)
}

/// Backlinks of `slug`, asserted equal on all three build paths.
fn backlinks(w: &Workspace, metas: &[PageMeta], root: &Path, slug: &str) -> Vec<Backlink> {
    let meta = page_meta(w, find_by_slug(w, slug).unwrap()).unwrap();
    let shape = |rows: &[Backlink]| {
        rows.iter()
            .map(|b| {
                format!(
                    "{} {:?} {:?} {:?}",
                    b.block_id, b.block_text, b.source_block_path, b.source_block.tokens
                )
            })
            .collect::<Vec<_>>()
    };
    let tree = build_backlink_index(w, root).for_page(w, &meta);
    let mut disk = build_backlink_index_from_disk(metas, root);
    let from_disk = disk.for_page(w, &meta);
    assert_eq!(shape(&tree), shape(&from_disk), "builders disagree");
    for m in metas {
        disk.reindex_page_from_disk(m, root);
    }
    assert_eq!(
        shape(&from_disk),
        shape(&disk.for_page(w, &meta)),
        "reindex disagrees"
    );
    from_disk
}

#[test]
fn a_page_property_ref_is_a_backlink_of_the_owning_page() {
    let dir = TempDir::new().unwrap();
    let (w, metas) = workspace_with(dir.path(), &[("authors", "[[AuthorName]]")], &[]);
    let rows = backlinks(&w, &metas, dir.path(), "authorname");
    assert_eq!(rows.len(), 1);
    let book = find_by_slug(&w, "book").unwrap();
    assert_eq!(rows[0].block_id, book.to_string());
    assert_eq!(rows[0].block_text, "authors:: [[AuthorName]]");
    assert_eq!(rows[0].source_page.as_ref().unwrap().slug, "book");
}

#[test]
fn a_namespaced_page_property_ref_claims_the_ancestor() {
    let dir = TempDir::new().unwrap();
    let (w, metas) = workspace_with(dir.path(), &[("topic", "[[os/linux]]")], &[]);
    assert_eq!(backlinks(&w, &metas, dir.path(), "os").len(), 1);
}

#[test]
fn what_is_not_a_link_indexes_nothing() {
    for (key, value) in [
        ("color", "#AuthorName"),
        ("note", "`[[AuthorName]]`"),
        ("note", "[[AuthorName"),
        ("from-template", "[[AuthorName]]"),
        ("alias", "[[AuthorName]]"),
        ("title", "[[AuthorName]]"),
    ] {
        let dir = TempDir::new().unwrap();
        let (w, metas) = workspace_with(dir.path(), &[(key, value)], &[]);
        assert!(
            backlinks(&w, &metas, dir.path(), "authorname").is_empty(),
            "{key}:: {value}"
        );
    }
}

#[test]
fn page_properties_share_one_row_beside_the_block_rows() {
    let dir = TempDir::new().unwrap();
    let (w, metas) = workspace_with(
        dir.path(),
        &[
            ("editor", "[[AuthorName]]"),
            ("authors", "[[AuthorName]]"),
            ("color", "#red"),
        ],
        &["by [[AuthorName]]"],
    );
    let texts: Vec<String> = backlinks(&w, &metas, dir.path(), "authorname")
        .into_iter()
        .map(|b| b.block_text)
        .collect();
    assert_eq!(
        texts,
        [
            "authors:: [[AuthorName]]\neditor:: [[AuthorName]]",
            "by [[AuthorName]]"
        ]
    );
}

#[test]
fn a_page_property_ref_is_linked_and_not_also_unlinked() {
    let dir = TempDir::new().unwrap();
    let (w, metas) = workspace_with(dir.path(), &[("authors", "[[AuthorName]]")], &[]);
    let meta = page_meta(&w, find_by_slug(&w, "authorname").unwrap()).unwrap();
    let index = build_backlink_index_from_disk_with_unlinked(&metas, dir.path());
    assert_eq!(index.for_page(&w, &meta).len(), 1);
    assert!(index.unlinked_for_page(&w, &meta).is_empty());
}
