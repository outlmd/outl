//! End-to-end: a folder of plain Markdown files → workspace.
//!
//! The fixture is a docs tree (`tests/fixtures/markdown-docs`) plus the
//! files a repo should not carry, materialised by `common::markdown`.

mod common;

use common::markdown::{case_pair_lands, materialise, snapshot};
use common::{import_into, import_with, open_test_ws, read, TestWs};
use outl_import::adapters::MarkdownAdapter;
use outl_import::{ImportOptions, ImportReport};
use outl_md::inline::{tokenize, InlineTok};
use outl_md::OutlineNode;
use std::collections::BTreeMap;

struct Imported {
    _src: tempfile::TempDir,
    ws: TestWs,
    report: ImportReport,
    /// `Foo.md` and `foo.md` are two notes (case-sensitive filesystem).
    case_pair: bool,
}

/// Notes in the materialised fixture: one fewer where `foo.md` lands on
/// `Foo.md` instead of beside it.
fn note_count(case_pair: bool) -> usize {
    if case_pair {
        20
    } else {
        19
    }
}

fn import_fixture() -> Imported {
    let src = materialise();
    let case_pair = case_pair_lands(src.path());
    let (ws, report) = import_with(&MarkdownAdapter, src.path());
    Imported {
        _src: src,
        ws,
        report,
        case_pair,
    }
}

/// `title:: ...` of every written page, keyed by file stem.
fn titles(ws: &TestWs) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(ws.root.join("pages")).expect("pages dir") {
        let path = entry.expect("entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        let text = read(&path);
        let title = text
            .lines()
            .find_map(|l| l.strip_prefix("title:: "))
            .unwrap_or("")
            .to_string();
        let stem = path
            .file_stem()
            .expect("stem")
            .to_string_lossy()
            .to_string();
        out.insert(stem, title);
    }
    out
}

fn page(ws: &TestWs, stem: &str) -> String {
    read(&ws.root.join(format!("pages/{stem}.md")))
}

fn blocks(ws: &TestWs, stem: &str) -> Vec<OutlineNode> {
    outl_md::parse(&page(ws, stem)).blocks
}

fn flatten<'a>(nodes: &'a [OutlineNode], out: &mut Vec<&'a OutlineNode>) {
    for n in nodes {
        out.push(n);
        flatten(&n.children, out);
    }
}

fn tags_in_workspace(ws: &TestWs) -> Vec<String> {
    let mut tags = Vec::new();
    for meta in outl_actions::page::list_all(&ws.workspace) {
        let id = outl_actions::page::find_by_slug(&ws.workspace, &meta.slug).expect("page node");
        outl_actions::walk_subtree(&ws.workspace, id, |n| {
            if let Some(text) = ws.workspace.block_text(n) {
                for tok in tokenize(&text) {
                    if let InlineTok::Tag { name } = tok {
                        tags.push(name.to_string());
                    }
                }
            }
            true
        });
    }
    tags.sort();
    tags.dedup();
    tags
}

#[test]
fn pages_get_distinct_meaningful_titles_and_files() {
    let i = import_fixture();
    let t = titles(&i.ws);
    let by_title = |title: &str| {
        t.iter()
            .find(|(_, v)| v.as_str() == title)
            .map(|(k, _)| k.clone())
    };
    for expected in [
        "Acme Docs",
        "README",
        "README (guides)",
        "Docs index",
        "index",
        "index (notes)",
        "Setup",
        "Setup (notes)",
        "Release Notes",
        "plain-prose",
        "2024-01-15",
        "structure",
        "Foo",
        "Nested guide",
        "Fix #123 regression",
    ]
    .into_iter()
    .chain(i.case_pair.then_some("foo (foo.md)"))
    {
        assert!(
            by_title(expected).is_some(),
            "missing page `{expected}` in {t:?}"
        );
    }
    assert_eq!(by_title("Setup").as_deref(), Some("setup"));
    assert_eq!(by_title("Setup (notes)").as_deref(), Some("setup-notes"));
    let mut stems: Vec<_> = t.keys().collect();
    stems.dedup();
    assert_eq!(stems.len(), t.len());
    let collisions = if i.case_pair { 4 } else { 3 };
    assert!(
        i.report.slug_collisions == collisions,
        "{}",
        i.report.slug_collisions
    );
}

#[test]
fn hidden_and_vendor_folders_and_other_files_are_not_pages() {
    let i = import_fixture();
    let t = titles(&i.ws);
    assert!(!t
        .values()
        .any(|v| v.contains("never") || v == "x" || v == "pkg"));
    assert!(!i.ws.root.join("pages/data.md").exists());
    let note_count = note_count(i.case_pair);
    assert_eq!(i.report.source_pages, note_count, "{:?}", i.report.warnings);
    assert_eq!(i.report.pages, note_count);
    let graph_warning = i
        .report
        .warnings
        .iter()
        .find(|w| w.page == "(graph)" && w.detail.contains("not notes"))
        .expect("aggregate warning");
    assert!(
        graph_warning.detail.contains(".json"),
        "{}",
        graph_warning.detail
    );
}

#[test]
fn headings_nest_and_lists_keep_depth() {
    let i = import_fixture();
    let b = blocks(&i.ws, "structure");
    let mut flat = Vec::new();
    flatten(&b, &mut flat);
    let top = &b[0];
    assert_eq!(top.text, "# Setext Title");
    let sub = top
        .children
        .iter()
        .find(|c| c.text == "## Setext Sub")
        .expect("sub heading");
    let paragraph = sub
        .children
        .iter()
        .find(|c| c.text.starts_with("A paragraph that"))
        .expect("paragraph under the heading");
    assert_eq!(
        paragraph.text,
        "A paragraph that\ncontinues on a second line."
    );
    let item = sub
        .children
        .iter()
        .find(|c| c.text == "top item")
        .expect("list item");
    let nested = item
        .children
        .iter()
        .find(|c| c.text == "nested item")
        .expect("nested");
    let ordered: Vec<&str> = nested.children.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(ordered, ["1. ordered one", "2. ordered two"]);
    assert!(flat.iter().any(|n| n.text == "TODO open task"));
    assert!(flat.iter().any(|n| n.text == "DONE finished task"));
    assert!(flat.iter().any(|n| n.text == "lazy item\ncontinues here"));
    let code = top
        .children
        .iter()
        .find(|c| c.text == "## Code")
        .expect("code heading");
    assert!(
        code.children.len() >= 3,
        "code, quote, html nest under `## Code`"
    );
}

#[test]
fn fenced_rust_block_is_byte_identical_in_the_written_file() {
    let i = import_fixture();
    let md = page(&i.ws, "structure");
    let fence = "```rust\n#[derive(Debug)]\nstruct Config {\n    path: std::path::PathBuf,\n}\n\n// std::fs::read\n# a comment line\nlet k = a::b::c();\n```";
    let b = blocks(&i.ws, "structure");
    let mut flat = Vec::new();
    flatten(&b, &mut flat);
    assert!(
        flat.iter().any(|n| n.text == fence),
        "fence changed in the parsed block text:\n{md}"
    );
}

#[test]
fn tables_quotes_and_html_stay_one_block_each() {
    let i = import_fixture();
    let readme = blocks(&i.ws, "acme-docs");
    let mut flat = Vec::new();
    flatten(&readme, &mut flat);
    assert!(flat
        .iter()
        .any(|n| n.text.starts_with("| Name | Owner |\n|------|-------|")));
    let s = blocks(&i.ws, "structure");
    let mut flat = Vec::new();
    flatten(&s, &mut flat);
    assert!(flat.iter().any(|n| n.text == "> A quote\n> over two lines"));
    assert!(flat
        .iter()
        .any(|n| n.text == "<div class=\"note\">\n  raw html\n</div>"));
}

#[test]
fn prose_key_value_lines_are_text_not_properties() {
    let i = import_fixture();
    let md = page(&i.ws, "acme-docs");
    let parsed = outl_md::parse(&md);
    for key in ["owner", "status"] {
        assert!(
            !parsed.properties.iter().any(|(k, _)| k == key),
            "`{key}` became a page property:\n{md}"
        );
    }
    let mut flat = Vec::new();
    flatten(&parsed.blocks, &mut flat);
    assert!(
        flat.iter().all(|n| n.properties.is_empty()),
        "block properties from prose"
    );
    let text = flat
        .iter()
        .find(|n| n.text.starts_with("owner:: platform team"))
        .expect("the prose line survives as text");
    assert_eq!(text.text, "owner:: platform team\nstatus:: draft");
}

#[test]
fn frontmatter_becomes_page_properties() {
    let i = import_fixture();
    let md = page(&i.ws, "release-notes");
    assert!(md.contains("status:: published"), "{md}");
    assert!(
        md.contains("tags:: release, docs") || md.contains("tags::"),
        "{md}"
    );
    assert!(
        !md.contains("aliases"),
        "dropped by the Obsidian policy:\n{md}"
    );
}

#[test]
fn literal_hash_tokens_never_become_tags() {
    let i = import_fixture();
    let tags = tags_in_workspace(&i.ws);
    for bad in ["12", "123", "include", "derive"] {
        assert!(
            !tags.iter().any(|t| t == bad),
            "`#{bad}` became a tag: {tags:?}"
        );
    }
    let md = page(&i.ws, "acme-docs");
    assert!(md.contains("issue`#12`"), "{md}");
    assert!(md.contains("`#123`"), "{md}");
    assert!(md.contains("`#include`"), "{md}");
    assert!(md.contains("C# client"), "C# must stay untouched:\n{md}");
    assert!(
        md.contains("[website](https://example.com/docs#top)"),
        "{md}"
    );
    assert!(
        i.report.tags_kept_literal >= 4,
        "{}",
        i.report.tags_kept_literal
    );
}

#[test]
fn double_colon_and_hash_inside_code_stay_untouched() {
    let i = import_fixture();
    let md = page(&i.ws, "structure");
    assert!(md.contains("#[derive(Debug)]"), "{md}");
    assert!(md.contains("let k = a::b::c();"), "{md}");
    assert!(!md.contains("`#["), "code must not be escaped:\n{md}");
}

#[test]
fn assets_are_copied_and_a_missing_one_keeps_its_link() {
    let i = import_fixture();
    let md = page(&i.ws, "nested-guide");
    assert!(md.contains("![diagram.png](assets/"), "{md}");
    assert!(md.contains("![missing](../nope.png)"), "{md}");
    assert!(
        md.contains("[setup guide](../setup.md)"),
        "a link to another note is a link, not an asset:\n{md}"
    );
    // The logo is referenced twice (content-addressed: one file on disk).
    assert_eq!(i.report.assets_copied, 3);
    assert_eq!(i.report.assets_missing, 1);
    let copied: Vec<_> = std::fs::read_dir(i.ws.root.join("assets"))
        .expect("assets dir")
        .collect();
    assert_eq!(copied.len(), 2);
}

#[test]
fn reference_definitions_are_not_tags_and_a_local_image_is_copied() {
    let i = import_fixture();
    let tags = tags_in_workspace(&i.ws);
    assert!(
        !tags.iter().any(|t| t == "top"),
        "`[t]: #top` became a tag: {tags:?}"
    );
    assert!(
        !tags.iter().any(|t| t == "brand"),
        "a definition title became a tag: {tags:?}"
    );
    let stem = titles(&i.ws)
        .into_iter()
        .find_map(|(stem, title)| (title == "Fix #123 regression").then_some(stem))
        .expect("regression page");
    let md = page(&i.ws, &stem);
    assert!(md.contains("[t]: `#top`"), "{md}");
    assert!(md.contains("[site]: https://example.com"), "{md}");
    assert!(md.contains("![logo.png](assets/"), "{md}");
    assert!(!md.contains("img/logo.png"), "{md}");
}

#[test]
fn no_assets_flag_copies_nothing() {
    let src = materialise();
    let opts = ImportOptions {
        import_assets: false,
        ..ImportOptions::default()
    };
    let mut ws = open_test_ws();
    let report = import_into(&MarkdownAdapter, src.path(), &mut ws, &opts);
    assert_eq!(report.assets_copied, 0);
    assert!(page(&ws, "nested-guide").contains("![diagram](../../img/diagram.png)"));
    let stem = titles(&ws)
        .into_iter()
        .find_map(|(stem, title)| (title == "Fix #123 regression").then_some(stem))
        .expect("regression page");
    let md = page(&ws, &stem);
    assert!(md.contains("[logo]: img/logo.png"), "{md}");
    assert!(md.contains("img/logo.png \"the `#brand` logo\""), "{md}");
    let tags = tags_in_workspace(&ws);
    assert!(!tags.iter().any(|t| t == "brand"), "{tags:?}");
}

#[test]
fn encoding_edge_cases_import_without_loss_or_panic() {
    let i = import_fixture();
    let t = titles(&i.ws);
    assert!(t.values().any(|v| v == "With BOM"), "BOM stripped: {t:?}");
    assert!(t.values().any(|v| v == "Windows file"), "{t:?}");
    assert!(t.values().any(|v| v == "Caf\u{FFFD} notes"), "{t:?}");
    assert!(t.values().any(|v| v == "empty"), "{t:?}");
    assert!(!page(&i.ws, "windows-file").contains('\r'));
    assert_eq!(i.report.files_decoded_lossy, 1);
    let w = i
        .report
        .warnings
        .iter()
        .find(|w| w.detail.contains("not valid UTF-8"))
        .expect("lossy decode warned");
    assert_eq!(w.page, "legacy/latin1.md");
}

#[test]
fn every_page_equals_its_projection_and_reparses_to_the_same_blocks() {
    let i = import_fixture();
    for meta in outl_actions::page::list_all(&i.ws.workspace) {
        let path = outl_actions::journal::page_md_path(&i.ws.root, &meta);
        if !path.exists() {
            continue;
        }
        let id = outl_actions::page::find_by_slug(&i.ws.workspace, &meta.slug).expect("page node");
        let on_disk = read(&path);
        assert_eq!(
            on_disk,
            outl_actions::journal::render_page_md(&i.ws.workspace, id),
            "{} is stale on arrival",
            path.display()
        );
        assert!(!on_disk.contains("<!--") || path.ends_with("structure.md"));
        assert!(
            !on_disk.contains("id::"),
            "{} carries an id",
            path.display()
        );
        let first = outl_md::parse(&on_disk);
        let again = outl_md::parse(&outl_md::render::render(&first));
        assert_eq!(first.blocks.len(), again.blocks.len());
    }
}

#[test]
fn reconciliation_balances_and_landing_is_measured() {
    let i = import_fixture();
    let rec = i.report.reconciliation.as_ref().expect("reconciled");
    assert!(rec.balanced, "{rec:?}");
    assert!(rec.landing_measured);
    assert!(rec.source_blocks_measured);
    assert_eq!(rec.pages_unaccounted, 0);
    assert_eq!(rec.blocks_unaccounted, 0);
    assert_eq!(rec.blocks_not_landed, 0);
}

#[test]
fn the_source_tree_is_byte_identical_after_the_import() {
    let src = materialise();
    let before = snapshot(src.path());
    let (_ws, _report) = import_with(&MarkdownAdapter, src.path());
    assert_eq!(before, snapshot(src.path()));
}

#[test]
fn dry_run_reports_without_writing() {
    let src = materialise();
    let report = outl_import::dry_run(&MarkdownAdapter, src.path(), &ImportOptions::default())
        .expect("dry run");
    assert_eq!(report.pages, note_count(case_pair_lands(src.path())));
    assert!(
        !report
            .reconciliation
            .as_ref()
            .expect("reconciled")
            .landing_measured
    );
}
