//! Unlinked references through the from-disk builder, and their
//! incremental upkeep.

use outl_actions::{
    append_block, apply_all_pages_md, build_backlink_index_from_disk_with_unlinked,
    build_backlink_index_with_unlinked, delete_page, edit_text, list_pages, open_or_create_page,
    page_meta, rename_page, set_property, BacklinkIndex, PageKind, PageMeta,
    UNLINKED_REFERENCES_KEY,
};
use outl_core::hlc::HlcGenerator;
use outl_core::id::{ActorId, NodeId};
use outl_core::property::PropValue;
use outl_core::workspace::Workspace;
use tempfile::TempDir;

struct Lab {
    ws: Workspace,
    hlc: HlcGenerator,
    root: TempDir,
}

impl Lab {
    fn new() -> Self {
        let actor = ActorId::new();
        Self {
            ws: Workspace::open_in_memory(actor).expect("workspace"),
            hlc: HlcGenerator::new(actor),
            root: TempDir::new().expect("tempdir"),
        }
    }

    fn page(&mut self, slug: &str, title: &str) -> NodeId {
        open_or_create_page(&mut self.ws, &self.hlc, slug, title, PageKind::Page).expect("page")
    }

    fn block(&mut self, parent: NodeId, text: &str) -> NodeId {
        append_block(&mut self.ws, &self.hlc, Some(parent), Some(text)).expect("block")
    }

    fn prop(&mut self, node: NodeId, key: &str, value: Option<&str>) {
        let value = value.map(|v| PropValue::Text(v.into()));
        set_property(&mut self.ws, &self.hlc, node, key, value).expect("property");
    }

    fn meta(&self, page: NodeId) -> PageMeta {
        page_meta(&self.ws, page).expect("meta")
    }

    fn project(&self) {
        let sweep = apply_all_pages_md(&self.ws, self.root.path());
        assert!(sweep.failures.is_empty(), "{:?}", sweep.failures);
    }

    fn index(&self) -> BacklinkIndex {
        self.project();
        build_backlink_index_from_disk_with_unlinked(&list_pages(&self.ws), self.root.path())
    }

    /// `(source slug, block text, matched)` for `page`.
    fn unlinked(&self, index: &BacklinkIndex, page: NodeId) -> Vec<(String, String, String)> {
        let mut out: Vec<_> = index
            .unlinked_for_page(&self.ws, &self.meta(page))
            .into_iter()
            .map(|u| {
                let source = u.backlink.source_page.expect("source").slug;
                (source, u.backlink.block_text, u.matched)
            })
            .collect();
        out.sort();
        out
    }

    /// The incrementally maintained index agrees with a fresh build.
    fn assert_fresh(&self, index: &BacklinkIndex, pages: &[NodeId]) {
        let fresh = self.index();
        for page in pages {
            assert_eq!(self.unlinked(index, *page), self.unlinked(&fresh, *page));
        }
    }
}

fn hit(source: &str, text: &str, matched: &str) -> (String, String, String) {
    (source.into(), text.into(), matched.into())
}

#[test]
fn both_builders_find_titles_and_aliases_but_not_linked_blocks() {
    let mut lab = Lab::new();
    let target = lab.page("ana-maria", "Ana Maria");
    lab.prop(target, "alias", Some("Aninha"));
    lab.block(target, "Ana Maria on her own page");
    let notes = lab.page("notes", "Notes");
    let parent = lab.block(notes, "meeting");
    lab.block(parent, "TODO call ANA MARIA");
    lab.block(notes, "aninha said");
    lab.block(notes, "[[Ana Maria]] and Ana Maria");
    lab.block(notes, "#ana-maria, Aninha");
    lab.block(notes, "[[Aninha]] is Aninha");

    let index = lab.index();
    let expected = vec![
        hit("notes", "aninha said", "aninha"),
        hit("notes", "call ANA MARIA", "ANA MARIA"),
    ];
    assert_eq!(lab.unlinked(&index, target), expected);

    let from_tree = build_backlink_index_with_unlinked(&lab.ws, lab.root.path());
    assert_eq!(lab.unlinked(&from_tree, target), expected);

    let rows = index.unlinked_for_page(&lab.ws, &lab.meta(target));
    let task = rows
        .iter()
        .find(|r| r.matched == "ANA MARIA")
        .expect("task");
    assert_eq!(task.backlink.ancestors.len(), 1);
    assert_eq!(task.backlink.ancestors[0].text, "meeting");
}

#[test]
fn the_page_can_opt_out() {
    let mut lab = Lab::new();
    let target = lab.page("data", "Data");
    let notes = lab.page("notes", "Notes");
    lab.block(notes, "some data");
    let index = lab.index();

    lab.prop(target, UNLINKED_REFERENCES_KEY, Some("false"));
    assert!(lab.unlinked(&index, target).is_empty());
    lab.prop(target, UNLINKED_REFERENCES_KEY, None);
    assert_eq!(lab.unlinked(&index, target).len(), 1);
}

#[test]
fn reindexing_follows_block_edits_and_name_changes() {
    let mut lab = Lab::new();
    let target = lab.page("data", "Data");
    let notes = lab.page("notes", "Notes");
    let block = lab.block(notes, "nothing yet");
    let mut index = lab.index();
    assert!(lab.unlinked(&index, target).is_empty());

    let reindex = |lab: &Lab, index: &mut BacklinkIndex, page: NodeId| {
        lab.project();
        index.reindex_page_from_disk(&lab.meta(page), lab.root.path());
    };

    edit_text(&mut lab.ws, &lab.hlc, block, "data and facts").expect("edit");
    reindex(&lab, &mut index, notes);
    assert_eq!(lab.unlinked(&index, target).len(), 1);

    // A new alias.
    lab.prop(target, "alias", Some("facts"));
    edit_text(&mut lab.ws, &lab.hlc, block, "only facts").expect("edit");
    reindex(&lab, &mut index, target);
    reindex(&lab, &mut index, notes);
    assert_eq!(
        lab.unlinked(&index, target),
        vec![hit("notes", "only facts", "facts")]
    );

    // A page created after the build, whose title takes the alias over.
    let facts = lab.page("facts", "Facts");
    reindex(&lab, &mut index, facts);
    assert!(lab.unlinked(&index, target).is_empty());
    assert_eq!(lab.unlinked(&index, facts).len(), 1);
    lab.assert_fresh(&index, &[target, facts]);

    // Deleted: the alias is free again.
    delete_page(&mut lab.ws, &lab.hlc, "facts").expect("delete");
    index.forget_page("facts");
    assert_eq!(lab.unlinked(&index, target).len(), 1);

    // Renamed to a new slug.
    rename_page(&mut lab.ws, &lab.hlc, "data", "metrics", Some("Metrics")).expect("rename");
    let renamed = outl_actions::find_by_slug(&lab.ws, "metrics").expect("renamed page");
    edit_text(&mut lab.ws, &lab.hlc, block, "metrics rule").expect("edit");
    index.forget_page("data");
    reindex(&lab, &mut index, renamed);
    reindex(&lab, &mut index, notes);
    assert_eq!(
        lab.unlinked(&index, renamed),
        vec![hit("notes", "metrics rule", "metrics")]
    );
}
