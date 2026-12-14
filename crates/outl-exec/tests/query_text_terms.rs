//! `text:` / `not-text:` match every word, in any order, ignoring case,
//! end-to-end through the real index.

#![cfg(feature = "lang-query")]

use std::path::{Path, PathBuf};

use outl_core::id::NodeId;
use outl_exec::{ExecContext, RuntimeRegistry};
use outl_md::block_index::IdentifiedNode;
use outl_md::index::{PageEntry, WorkspaceIndex};
use tempfile::TempDir;

/// One block: text, plus the `key:: value` properties it carries.
struct Block(&'static str, &'static [(&'static str, &'static str)]);

fn index_with(blocks: &[Block], root: &Path) -> (WorkspaceIndex, Vec<NodeId>) {
    let mut idx = WorkspaceIndex::default();
    let page_path = root.join("pages/notes.md");
    idx.insert_page(PageEntry {
        path: page_path.clone(),
        slug: "notes".to_string(),
        title: "Notes".to_string(),
        icon: None,
        is_journal: false,
        is_template: false,
        pinned: false,
        page_type: None,
        aliases: Vec::new(),
    });
    let nodes: Vec<IdentifiedNode> = blocks
        .iter()
        .map(|Block(text, props)| IdentifiedNode {
            id: NodeId::new(),
            text: (*text).to_string(),
            properties: props
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
            children: Vec::new(),
        })
        .collect();
    let ids = nodes.iter().map(|n| n.id).collect();
    idx.collect_page_blocks_from_tree("notes", &page_path, &nodes);
    idx.collect_refs_from_indexed();
    (idx, ids)
}

fn empty_root() -> (TempDir, PathBuf) {
    let dir = TempDir::new().unwrap();
    std::fs::create_dir_all(dir.path().join("pages")).unwrap();
    let root = dir.path().to_path_buf();
    (dir, root)
}

/// Assert that `dsl` matched exactly `expected`.
///
/// Order-insensitive on purpose: the runtime walks a hash map and only
/// `sort:` promises an order, so pinning emission order here would be
/// a flaky test asserting something the DSL never claimed.
fn assert_matches(dsl: &str, index: &WorkspaceIndex, root: &Path, expected: &[NodeId]) {
    let mut got = run(dsl, index, root);
    let mut want = expected.to_vec();
    got.sort();
    want.sort();
    assert_eq!(got, want, "query:\n{dsl}");
}

/// Run `dsl` against `index` and return the ids it matched.
fn run(dsl: &str, index: &WorkspaceIndex, root: &Path) -> Vec<NodeId> {
    let runtime = RuntimeRegistry::with_builtins()
        .get("query")
        .expect("the query runtime is registered");
    let ctx = ExecContext {
        workspace_root: root.to_path_buf(),
        index: Some(index),
        ..Default::default()
    };
    let out = runtime.execute(dsl, &ctx).expect("the query runs");
    out.stdout
        .lines()
        .map(|line| {
            let handle = line
                .trim_start_matches("!((")
                .trim_end_matches("))")
                .to_string();
            index
                .resolve_block_ref(&handle)
                .unwrap_or_else(|| panic!("handle {handle} resolves"))
                .id
        })
        .collect()
}

const CORPUS: &[Block] = &[
    Block("TermA TermB TermC", &[]),
    Block("termb alone", &[]),
    Block("TERMC then terma", &[]),
    Block("nothing relevant", &[]),
];

fn fixture() -> (TempDir, PathBuf, WorkspaceIndex, Vec<NodeId>) {
    let (dir, root) = empty_root();
    let (index, ids) = index_with(CORPUS, &root);
    (dir, root, index, ids)
}

#[test]
fn text_matches_words_in_any_order() {
    let (_d, root, index, ids) = fixture();
    assert_matches("text: termc terma", &index, &root, &[ids[0], ids[2]]);
}

#[test]
fn text_with_an_uppercase_query_is_case_insensitive() {
    let (_d, root, index, ids) = fixture();
    assert_matches("text: TERMA", &index, &root, &[ids[0], ids[2]]);
}

#[test]
fn text_requires_every_word() {
    let (_d, root, index, _ids) = fixture();
    assert_matches("text: terma termd", &index, &root, &[]);
}

#[test]
fn not_text_is_the_exact_complement_of_text() {
    let (_d, root, index, ids) = fixture();
    let mut hits = run("text: terma termc", &index, &root);
    let rest = run("not-text: terma termc", &index, &root);
    assert!(hits.iter().all(|h| !rest.contains(h)), "overlap");
    hits.extend(rest);
    hits.sort();
    let mut all = ids.clone();
    all.sort();
    assert_eq!(hits, all);
}
