//! A `[[page]]` inside a block's property value is a backlink; a `#tag`
//! there is not. Asserted on both index builders, for the reason
//! `page_embed_backlinks.rs` states: the workspace walk and the from-disk
//! walk must agree.

use std::path::Path;

use outl_actions::{
    append_block, apply_page_md_with_sidecar, build_backlink_index, build_backlink_index_from_disk,
    find_by_slug, list_pages, open_or_create_page, page_meta, set_property, PageKind, PageMeta,
};
use outl_core::hlc::HlcGenerator;
use outl_core::id::ActorId;
use outl_core::property::PropValue;
use outl_core::storage::JsonlStorage;
use outl_core::workspace::Workspace;
use tempfile::TempDir;

type Note<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)]);

/// Pages `(slug, block text, [(prop key, value)])`, projected and reopened.
fn workspace_with(root: &Path, notes: &[Note]) -> (Workspace, Vec<PageMeta>) {
    let ops_dir = root.join("ops");
    let actor = ActorId::new();
    let hlc = HlcGenerator::new(actor);
    {
        let storage = JsonlStorage::open(ops_dir.clone(), actor).unwrap();
        let mut w =
            Workspace::open_with_storage(actor, Box::new(storage), Some(root.to_path_buf()))
                .unwrap();
        for (slug, text, props) in notes {
            let page = open_or_create_page(&mut w, &hlc, slug, slug, PageKind::Page).unwrap();
            let block = append_block(&mut w, &hlc, Some(page), Some(text)).unwrap();
            for (k, v) in *props {
                set_property(&mut w, &hlc, block, k, Some(PropValue::Text((*v).into()))).unwrap();
            }
        }
        for meta in list_pages(&w) {
            let id = find_by_slug(&w, &meta.slug).unwrap();
            apply_page_md_with_sidecar(&w, root, id).unwrap();
        }
    }
    let storage = JsonlStorage::open(ops_dir, actor).unwrap();
    let w =
        Workspace::open_with_storage(actor, Box::new(storage), Some(root.to_path_buf())).unwrap();
    let metas = list_pages(&w);
    (w, metas)
}

/// Texts of blocks back-linking to `slug`, asserted equal on both builders.
fn backlink_texts(w: &Workspace, metas: &[PageMeta], root: &Path, slug: &str) -> Vec<String> {
    let id = find_by_slug(w, slug).expect("page exists");
    let meta = page_meta(w, id).expect("page meta");
    let mut from_tree: Vec<String> = build_backlink_index(w, root)
        .for_page(w, &meta)
        .into_iter()
        .map(|b| b.block_text)
        .collect();
    let mut from_disk: Vec<String> = build_backlink_index_from_disk(metas, root)
        .for_page(w, &meta)
        .into_iter()
        .map(|b| b.block_text)
        .collect();
    from_tree.sort();
    from_disk.sort();
    assert_eq!(
        from_tree, from_disk,
        "the workspace and from-disk builders disagree about `{slug}`"
    );
    from_tree
}

#[test]
fn both_index_builders_agree_on_property_refs() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    let (w, metas) = workspace_with(
        root,
        &[
            ("2026-12-20", "the day", &[]),
            ("avelino", "me", &[]),
            (
                "todoist-casa",
                "buy milk",
                &[("scheduled", "[[2026-12-20]]"), ("owner", "[[avelino]]")],
            ),
            ("paint", "paint it", &[("color", "#ff0000")]),
        ],
    );

    assert_eq!(
        backlink_texts(&w, &metas, root, "2026-12-20"),
        vec!["buy milk".to_string()]
    );
    assert_eq!(
        backlink_texts(&w, &metas, root, "avelino"),
        vec!["buy milk".to_string()]
    );
}

#[test]
fn a_tag_in_a_property_value_indexes_nothing() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    let (w, metas) = workspace_with(
        root,
        &[
            ("ff0000", "red", &[]),
            ("paint", "paint it", &[("color", "#ff0000")]),
        ],
    );
    assert!(backlink_texts(&w, &metas, root, "ff0000").is_empty());
}

#[test]
fn a_ref_in_text_and_in_a_property_is_one_backlink() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    let (w, metas) = workspace_with(
        root,
        &[
            ("a", "target", &[]),
            ("b", "see [[a]]", &[("rel", "[[a]]")]),
        ],
    );
    assert_eq!(
        backlink_texts(&w, &metas, root, "a"),
        vec!["see [[a]]".to_string()]
    );
}
