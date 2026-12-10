//! Lines comrak puts in no node (link reference definitions): they run
//! through the prose hook, and the asset scan reads them as definitions.

use super::tests::{parse, tree};
use crate::ir::{AssetSource, BlockContent, ImportGraph, Inline, PageBody};
use outl_md::inline::{tokenize, InlineTok};

fn block_texts(graph: &ImportGraph) -> Vec<String> {
    fn walk(blocks: &[crate::ir::ImportBlock], out: &mut Vec<String>) {
        for b in blocks {
            if let BlockContent::Inline(toks) = &b.content {
                out.push(
                    toks.iter()
                        .map(|t| match t {
                            Inline::Text(s) => s.clone(),
                            other => format!("{other:?}"),
                        })
                        .collect(),
                );
            }
            walk(&b.children, out);
        }
    }
    let mut out = Vec::new();
    for page in &graph.pages {
        if let PageBody::Outline(blocks) = &page.body {
            walk(blocks, &mut out);
        }
    }
    out
}

#[test]
fn an_anchor_definition_does_not_become_a_tag() {
    let d = tree(&[("a.md", "# T\n\nSee [top][t].\n\n[t]: #top\n")]);
    let (graph, report) = parse(d.path());
    let texts = block_texts(&graph);
    assert!(texts.contains(&"[t]: `#top`".to_string()), "{texts:?}");
    assert_eq!(report.tags_kept_literal, 1);
    for t in &texts {
        assert!(
            !tokenize(t)
                .iter()
                .any(|tok| matches!(tok, InlineTok::Tag { .. })),
            "{t}"
        );
    }
    assert!(graph.assets.is_empty());
}

#[test]
fn a_definition_naming_a_local_file_is_an_asset_of_the_notes_folder() {
    let d = tree(&[
        ("docs/a.md", "Logo ![logo][l]\n\n[l]: img/logo.png\n"),
        ("docs/img/logo.png", "png"),
    ]);
    let (graph, _) = parse(d.path());
    assert_eq!(graph.assets.len(), 1);
    assert_eq!(graph.assets[0].original, "[l]: img/logo.png");
    let AssetSource::Local(abs) = &graph.assets[0].source else {
        panic!("expected a local asset");
    };
    assert!(abs.ends_with("docs/img/logo.png"), "{abs:?}");
    let texts = block_texts(&graph);
    assert!(
        texts.contains(&crate::ir::asset_placeholder(0)),
        "{texts:?}"
    );
}

#[test]
fn urls_and_note_links_in_definitions_stay_byte_for_byte() {
    let d = tree(&[(
        "a.md",
        "Text\n\n[x]: https://example.com\n[n]: other.md\n[f]: #frag\n",
    )]);
    let (graph, _) = parse(d.path());
    assert!(graph.assets.is_empty());
    let texts = block_texts(&graph);
    assert!(
        texts.contains(&"[x]: https://example.com\n[n]: other.md\n[f]: `#frag`".to_string()),
        "{texts:?}"
    );
}

#[test]
fn a_definition_leaving_the_source_folder_is_kept_and_warned() {
    let d = tree(&[(
        "notes/a.md",
        "Text\n\n[s]: ../../secret.png\n[a]: /etc/passwd\n",
    )]);
    let (graph, report) = parse(d.path());
    assert!(graph.assets.is_empty());
    let texts = block_texts(&graph);
    assert!(
        texts.contains(&"[s]: ../../secret.png\n[a]: /etc/passwd".to_string()),
        "{texts:?}"
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.page == "notes/a.md" && w.detail.contains("outside the source folder")),
        "{:?}",
        report.warnings
    );
}

#[test]
fn a_climb_that_stays_inside_the_source_is_still_read() {
    let d = tree(&[("notes/a.md", "![i](../img/x.png)\n"), ("img/x.png", "png")]);
    let (graph, _) = parse(d.path());
    assert_eq!(graph.assets.len(), 1);
}

#[cfg(unix)]
#[test]
fn a_symlink_pointing_outside_the_source_is_never_read() {
    let outside = tree(&[("secret.png", "png")]);
    let d = tree(&[("a.md", "![i](leak/secret.png)\n")]);
    std::os::unix::fs::symlink(outside.path(), d.path().join("leak")).expect("symlink");
    let (graph, report) = parse(d.path());
    assert!(graph.assets.is_empty());
    assert!(report
        .warnings
        .iter()
        .any(|w| w.detail.contains("outside the source folder")));
}

#[test]
fn a_tag_in_an_asset_definition_title_is_wrapped_and_counted() {
    let d = tree(&[
        (
            "a.md",
            "P\n\n[l]: img/l.png \"the #brand logo\"\n[m]: missing.png \"#other\"\n",
        ),
        ("img/l.png", "png"),
    ]);
    let (graph, report) = parse(d.path());
    // Both lines are assets; the line restored on `--no-assets` or a
    // missing file carries no live tag, and the path is untouched.
    let originals: Vec<_> = graph.assets.iter().map(|a| a.original.clone()).collect();
    assert_eq!(
        originals,
        vec![
            "[l]: img/l.png \"the `#brand` logo\"".to_string(),
            "[m]: missing.png \"`#other`\"".to_string(),
        ]
    );
    assert_eq!(report.tags_kept_literal, 2);
    for a in &graph.assets {
        assert!(
            !tokenize(&a.original)
                .iter()
                .any(|tok| matches!(tok, InlineTok::Tag { .. })),
            "{}",
            a.original
        );
    }
}

#[test]
fn a_hash_inside_a_definition_path_is_not_rewritten() {
    let d = tree(&[("a.md", "P\n\n[l]: img/#1.png\n"), ("img/#1.png", "png")]);
    let (graph, _) = parse(d.path());
    assert_eq!(graph.assets.len(), 1);
    assert!(graph.assets[0].original.contains("img/#1.png"));
}
