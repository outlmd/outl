//! Blocks hosted by a template page (`template:: <name>` with a
//! non-empty value) are placeholders, so a query never returns them
//! unless it says `templates: include`.
//!
//! The workspace is real files plus sidecars: a page without a
//! readable sidecar contributes no blocks to the index, which would
//! make every "excluded" assertion pass vacuously. Each exclusion is
//! therefore paired with an `include` run that must find them.

#![cfg(feature = "lang-query")]

use std::fs;
use std::path::Path;

use outl_core::id::NodeId;
use outl_exec::{run_query_dsl, run_query_dsl_with_index, run_query_structured, QueryParams};
use outl_md::index::WorkspaceIndex;
use outl_md::sidecar::{self, file_hash, Sidecar, SidecarBlock};
use outl_md::write_atomic;
use tempfile::TempDir;

fn write_page(root: &Path, rel: &str, header: &str, blocks: &[&str]) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().expect("page has a parent")).expect("mkdir");
    let mut md = header.to_string();
    for text in blocks {
        md.push_str(&format!("- {text}\n"));
    }
    write_atomic(&path, md.as_bytes()).expect("write md");
    let mut sc = Sidecar::new_for_page(NodeId::new(), &file_hash(&md));
    for (i, text) in blocks.iter().enumerate() {
        // Property lines under a bullet are not part of the block text.
        let body = text.lines().next().unwrap_or_default();
        sc.blocks
            .push(SidecarBlock::from_text(NodeId::new(), i + 1, 0, body));
    }
    sidecar::write(&sidecar::sidecar_path_for(&path), &sc).expect("write sidecar");
}

fn workspace() -> TempDir {
    let dir = TempDir::new().expect("tempdir");
    let r = dir.path();
    write_page(
        r,
        "pages/templates-entrevista.md",
        "title:: templates/entrevista\ntemplate:: entrevista\n\n",
        &["TODO pergunta 1", "TODO pergunta 2", "TODO pergunta 3"],
    );
    write_page(r, "pages/projeto.md", "", &["TODO ship a", "TODO ship b"]);
    write_page(
        r,
        "journals/2026_12_13.md",
        "",
        &["TODO from the template\n  from-template:: entrevista"],
    );
    write_page(
        r,
        "pages/vazio.md",
        "template::   \n\n",
        &["TODO blank value"],
    );
    write_page(
        r,
        "pages/templates-journal.md",
        "title:: templates/journal\ntemplate:: journal\n\n",
        &["TODO journal placeholder"],
    );
    dir
}

fn pages_of(dsl: &str, root: &Path) -> Vec<String> {
    let mut v: Vec<String> = run_query_dsl(dsl, root)
        .expect("query runs")
        .into_iter()
        .map(|h| h.page)
        .collect();
    v.sort();
    v
}

#[test]
fn template_pages_are_excluded_by_default() {
    let dir = workspace();
    let pages = pages_of("status: todo", dir.path());
    assert_eq!(pages.len(), 4, "got {pages:?}");
    assert!(pages.iter().all(|p| !p.starts_with("templates-")));
    assert!(
        pages.contains(&"vazio".to_string()),
        "blank template:: is not a template"
    );
    assert_eq!(pages.iter().filter(|p| *p == "projeto").count(), 2);
}

#[test]
fn blocks_created_from_a_template_stay_visible() {
    let dir = workspace();
    let hits = run_query_dsl("prop: from-template: entrevista", dir.path()).expect("runs");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].page, "2026_12_13");
}

#[test]
fn include_brings_template_pages_back() {
    let dir = workspace();
    let pages = pages_of("status: todo\ntemplates: include", dir.path());
    assert_eq!(pages.len(), 8, "got {pages:?}");
    assert_eq!(
        pages
            .iter()
            .filter(|p| *p == "templates-entrevista")
            .count(),
        3
    );
    assert_eq!(
        pages.iter().filter(|p| *p == "templates-journal").count(),
        1
    );
    let explicit = pages_of("status: todo\ntemplates: exclude", dir.path());
    assert_eq!(explicit.len(), 4);
}

#[test]
fn negative_filter_sort_and_limit_see_only_visible_blocks() {
    let dir = workspace();
    let hits = run_query_dsl("not-status: done\nsort: page\nlimit: 2", dir.path()).expect("runs");
    assert_eq!(hits.len(), 2);
    assert!(hits.iter().all(|h| !h.page.starts_with("templates-")));
}

#[test]
fn an_injected_index_is_filtered_the_same_way() {
    let dir = workspace();
    let index = WorkspaceIndex::build(dir.path());
    let hits = run_query_dsl_with_index("status: todo", &index).expect("runs");
    assert_eq!(hits.len(), 4);
}

#[test]
fn a_bad_value_is_a_parse_error() {
    let dir = workspace();
    let err = run_query_dsl("templates: bogus", dir.path()).expect_err("must not parse");
    assert!(err.contains("templates"), "{err}");
    let err = run_query_dsl("not-templates: include", dir.path()).expect_err("not negatable");
    assert!(err.contains("unknown key"), "{err}");
}

#[test]
fn structured_params_opt_in() {
    let dir = workspace();
    let base = QueryParams {
        status: Some("todo".into()),
        ..Default::default()
    };
    assert_eq!(
        run_query_structured(&base, dir.path()).expect("runs").len(),
        4
    );
    let with = QueryParams {
        include_templates: true,
        ..base
    };
    assert_eq!(
        run_query_structured(&with, dir.path()).expect("runs").len(),
        8
    );
}
