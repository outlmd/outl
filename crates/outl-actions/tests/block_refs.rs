//! Incoming block references: the count rule and the list rows.

use std::fs;
use std::path::Path;

use outl_actions::page::{find_by_slug, open_or_create, page_meta, PageKind};
use outl_actions::{
    append_block, apply_page_md_with_sidecar, block_ref_backlinks, block_ref_counts,
};
use outl_core::hlc::HlcGenerator;
use outl_core::id::{ActorId, NodeId};
use outl_core::workspace::Workspace;
use tempfile::TempDir;

struct Fixture {
    workspace: Workspace,
    hlc: HlcGenerator,
    dir: TempDir,
}

impl Fixture {
    fn new() -> Self {
        let actor = ActorId::new();
        let dir = TempDir::new().unwrap();
        fs::create_dir_all(dir.path().join("pages")).unwrap();
        fs::create_dir_all(dir.path().join("journals")).unwrap();
        Self {
            workspace: Workspace::open_in_memory(actor).unwrap(),
            hlc: HlcGenerator::new(actor),
            dir,
        }
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn page(&mut self, slug: &str, title: &str) -> NodeId {
        open_or_create(&mut self.workspace, &self.hlc, slug, title, PageKind::Page).unwrap()
    }

    fn block(&mut self, parent: NodeId, text: &str) -> NodeId {
        append_block(&mut self.workspace, &self.hlc, Some(parent), Some(text)).unwrap()
    }

    fn project(&self, page: NodeId) {
        apply_page_md_with_sidecar(&self.workspace, self.root(), page).unwrap();
    }

    fn handle_of(&self, id: NodeId) -> String {
        outl_actions::index::derive(&self.workspace, self.root())
            .block_by_id(id)
            .expect("block is indexed")
            .ref_handle
            .clone()
    }

    fn meta_for(&self, slug: &str) -> Option<outl_actions::page::PageMeta> {
        let id = find_by_slug(&self.workspace, slug)?;
        page_meta(&self.workspace, id)
    }
}

/// `target` holds one block; `a` and `b` cite it (`a` twice in one block,
/// `b` through a nested block and an embed), and `unrelated` cites nothing.
fn graph() -> (Fixture, NodeId, NodeId) {
    let mut f = Fixture::new();
    let target = f.page("target", "Target");
    let cited = f.block(target, "the block everyone cites");
    let lonely = f.block(target, "nobody cites me");
    f.project(target);
    let h = f.handle_of(cited);

    let a = f.page("a", "Alpha");
    f.block(a, &format!("twice (({h})) and again (({h}))"));
    f.project(a);

    let b = f.page("b", "Beta");
    let parent = f.block(b, "context line");
    f.block(parent, &format!("nested (({h}))"));
    f.block(b, &format!("!(({h}))"));
    f.project(b);
    (f, cited, lonely)
}

#[test]
fn count_is_distinct_citing_blocks_across_refs_and_embeds() {
    let (f, cited, lonely) = graph();
    let index = outl_md::index::WorkspaceIndex::build(f.root());
    let counts = block_ref_counts(&index, &[cited, lonely]);
    assert!(
        index.block_refs_to(cited).len() > 3,
        "the double citation is two edges, so a raw edge count would over-count"
    );
    assert_eq!(counts.get(&cited), Some(&3));
}

#[test]
fn zero_is_omitted() {
    let (f, cited, lonely) = graph();
    let index = outl_md::index::WorkspaceIndex::build(f.root());
    let counts = block_ref_counts(&index, &[cited, lonely]);
    assert!(!counts.contains_key(&lonely));
    assert_eq!(counts.len(), 1);
    assert!(block_ref_counts(&index, &[]).is_empty());
}

#[test]
fn list_carries_page_crumbs_and_path_in_page_order() {
    let (f, cited, _) = graph();
    let index = outl_md::index::WorkspaceIndex::build(f.root());
    let rows = block_ref_backlinks(&index, f.root(), cited, |s| f.meta_for(s));
    let shape: Vec<(String, Vec<usize>, usize)> = rows
        .iter()
        .map(|r| {
            (
                r.source_page.as_ref().unwrap().slug.clone(),
                r.source_block_path.clone(),
                r.ancestors.len(),
            )
        })
        .collect();
    assert_eq!(
        shape,
        vec![
            ("a".into(), vec![0], 0),
            ("b".into(), vec![0, 0], 1),
            ("b".into(), vec![1], 0),
        ]
    );
    assert_eq!(rows[1].ancestors[0].text, "context line");
    assert!(rows[0]
        .source_path
        .as_ref()
        .unwrap()
        .ends_with("pages/a.md"));
    assert!(rows[0].block_text.contains("twice"));
}

#[test]
fn a_stale_path_or_unknown_page_is_skipped() {
    let (f, cited, _) = graph();
    let index = outl_md::index::WorkspaceIndex::build(f.root());
    // Page `b` shrinks on disk after the index was built.
    fs::write(f.root().join("pages/b.md"), "- only line\n").unwrap();
    let rows = block_ref_backlinks(&index, f.root(), cited, |s| f.meta_for(s));
    assert_eq!(
        rows.len(),
        1,
        "both paths on page b no longer resolve to a citer"
    );
    assert_eq!(rows[0].source_page.as_ref().unwrap().slug, "a");

    let none = block_ref_backlinks(&index, f.root(), cited, |_| None);
    assert!(none.is_empty());
}
