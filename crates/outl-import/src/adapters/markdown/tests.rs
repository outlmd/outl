//! Discovery, encoding, titles, collisions and the literal escape.

use super::discover::{decode, discover, SourceNote};
use super::literal::escape_tags;
use super::names::{assign_unique_titles, prepare};
use super::MarkdownAdapter;
use crate::adapter::SourceAdapter;
use crate::ir::{BlockContent, ImportGraph, PageBody, PageName};
use crate::report::ImportReport;
use std::fs;
use std::path::Path;

pub(super) fn tree(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    for (rel, content) in files {
        let p = dir.path().join(rel);
        fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        fs::write(p, content).expect("write");
    }
    dir
}

pub(super) fn parse(src: &Path) -> (ImportGraph, ImportReport) {
    let mut report = ImportReport::new("markdown");
    let graph = MarkdownAdapter.parse(src, &mut report).expect("parse");
    (graph, report)
}

fn titles(graph: &ImportGraph) -> Vec<String> {
    graph
        .pages
        .iter()
        .map(|p| match &p.name {
            PageName::Named(t) => t.clone(),
            PageName::Journal(d) => d.to_string(),
        })
        .collect()
}

// --- discovery ---------------------------------------------------------

#[test]
fn hidden_and_vendor_dirs_are_never_read() {
    let d = tree(&[
        ("keep.md", "x"),
        (".git/HEAD.md", "x"),
        (".obsidian/n.md", "x"),
        ("node_modules/pkg/README.md", "x"),
        ("target/doc/a.md", "x"),
        ("sub/.hidden.md", "x"),
    ]);
    let mut report = ImportReport::new("markdown");
    let notes = discover(d.path(), &mut report).expect("discover");
    let rels: Vec<&str> = notes.iter().map(|n| n.rel.as_str()).collect();
    assert_eq!(rels, ["keep.md"]);
    assert_eq!(report.source_pages, 1);
}

#[test]
fn non_note_files_land_in_one_aggregate_warning() {
    let d = tree(&[
        ("a.md", "x"),
        ("data.json", "{}"),
        ("more.json", "{}"),
        ("img/p.PNG", "x"),
        ("Makefile", "x"),
    ]);
    let (_, report) = parse(d.path());
    let graph_warnings: Vec<_> = report
        .warnings
        .iter()
        .filter(|w| w.page == "(graph)")
        .collect();
    assert_eq!(graph_warnings.len(), 1, "{:?}", report.warnings);
    let w = &graph_warnings[0].detail;
    assert!(w.contains("2 .json") && w.contains("1 .png") && w.contains("1 (no extension)"));
    assert_eq!(report.source_pages, 1, "only notes count as pages");
}

#[test]
fn markdown_extension_is_case_insensitive() {
    let d = tree(&[
        ("a.MD", "x"),
        ("b.markdown", "x"),
        ("c.Markdown", "x"),
        ("d.txt", "x"),
    ]);
    let mut report = ImportReport::new("markdown");
    let notes = discover(d.path(), &mut report).expect("discover");
    assert_eq!(notes.len(), 3);
}

#[test]
fn files_are_visited_in_sorted_order() {
    let d = tree(&[
        ("z.md", "x"),
        ("a/b.md", "x"),
        ("a.md", "x"),
        ("m/n.md", "x"),
    ]);
    let mut report = ImportReport::new("markdown");
    let notes = discover(d.path(), &mut report).expect("discover");
    let rels: Vec<&str> = notes.iter().map(|n| n.rel.as_str()).collect();
    let mut sorted = rels.clone();
    sorted.sort_unstable();
    assert_eq!(rels.len(), 4);
    // walkdir sorts each directory by name, so siblings are ordered and
    // the walk is identical on every run.
    let again: Vec<String> = discover(d.path(), &mut ImportReport::new("markdown"))
        .expect("discover")
        .into_iter()
        .map(|n| n.rel)
        .collect();
    assert_eq!(rels, again.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(rels, ["a/b.md", "a.md", "m/n.md", "z.md"]);
}

#[cfg(unix)]
#[test]
fn symlinks_are_not_followed() {
    let outside = tree(&[("secret.md", "outside the folder")]);
    let d = tree(&[("real.md", "x")]);
    std::os::unix::fs::symlink(outside.path().join("secret.md"), d.path().join("link.md"))
        .expect("symlink file");
    std::os::unix::fs::symlink(outside.path(), d.path().join("linked-dir")).expect("symlink dir");
    let (graph, report) = parse(d.path());
    assert_eq!(titles(&graph), ["real"]);
    let w = &report
        .warnings
        .iter()
        .find(|w| w.page == "(graph)")
        .expect("warned")
        .detail;
    assert!(w.contains("2 symlinks (not followed)"), "{w}");
}

#[test]
fn an_empty_folder_warns_instead_of_importing_silently() {
    let d = tree(&[("notes.txt", "x")]);
    let (graph, report) = parse(d.path());
    assert!(graph.pages.is_empty());
    assert!(report.warnings.iter().any(|w| w.detail.contains("no .md")));
}

#[test]
fn a_file_as_the_source_is_refused() {
    let d = tree(&[("a.md", "x")]);
    let mut report = ImportReport::new("markdown");
    assert!(MarkdownAdapter
        .parse(&d.path().join("a.md"), &mut report)
        .is_err());
}

#[test]
fn detect_never_claims_a_folder() {
    let d = tree(&[("a.md", "x"), (".obsidian/app.json", "{}")]);
    assert!(!MarkdownAdapter::detect(d.path()));
}

// --- encoding ----------------------------------------------------------

#[test]
fn invalid_utf8_decodes_with_replacement_and_warns_with_path() {
    let mut report = ImportReport::new("markdown");
    let text = decode(b"caf\xE9 ok", "docs/old.md", &mut report);
    assert_eq!(text, "caf\u{FFFD} ok");
    assert_eq!(report.files_decoded_lossy, 1);
    let w = &report.warnings[0];
    assert_eq!(w.page, "docs/old.md");
    assert!(w.detail.contains("not valid UTF-8"));
}

#[test]
fn bom_is_stripped() {
    let mut report = ImportReport::new("markdown");
    assert_eq!(
        decode(b"\xEF\xBB\xBF# Title\n", "a.md", &mut report),
        "# Title\n"
    );
    assert_eq!(report.files_decoded_lossy, 0);
}

#[test]
fn crlf_and_lone_cr_become_lf() {
    let mut report = ImportReport::new("markdown");
    assert_eq!(decode(b"a\r\nb\rc\n", "a.md", &mut report), "a\nb\nc\n");
}

#[test]
fn empty_file_is_an_empty_page() {
    let d = tree(&[("empty.md", "")]);
    let (graph, report) = parse(d.path());
    assert_eq!(titles(&graph), ["empty"]);
    assert!(matches!(&graph.pages[0].body, PageBody::Outline(b) if b.is_empty()));
    assert_eq!(report.source_pages, 1);
}

#[cfg(unix)]
#[test]
fn an_unreadable_note_is_skipped_by_name_and_does_not_abort() {
    use std::os::unix::fs::PermissionsExt;
    let d = tree(&[("ok.md", "fine\n"), ("locked.md", "secret\n")]);
    let locked = d.path().join("locked.md");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("chmod");
    if fs::read(&locked).is_ok() {
        return; // running as a user that ignores permissions
    }
    let (graph, report) = parse(d.path());
    assert_eq!(titles(&graph), ["ok"]);
    assert_eq!(report.skipped.len(), 1);
    assert_eq!(report.skipped[0].path, "locked.md");
    assert_eq!(
        report.source_pages, 2,
        "the unreadable note is still in the denominator"
    );
}

// --- titles and collisions --------------------------------------------

fn prepared_titles(files: &[(&str, &str)]) -> (Vec<String>, ImportReport) {
    let d = tree(files);
    let mut report = ImportReport::new("markdown");
    let notes = discover(d.path(), &mut report).expect("discover");
    let mut pages: Vec<_> = notes.iter().map(|n| prepare(n, &mut report)).collect();
    assign_unique_titles(&mut pages, &mut report);
    (pages.iter().map(|p| p.title.clone()).collect(), report)
}

#[test]
fn frontmatter_title_wins_over_h1() {
    let (t, _) = prepared_titles(&[("a.md", "---\ntitle: From FM\n---\n# From H1\n\nbody\n")]);
    assert_eq!(t, ["From FM"]);
}

#[test]
fn h1_is_stripped_only_when_it_becomes_the_title() {
    let d = tree(&[
        ("with-h1.md", "# Real Title\n\nbody\n"),
        ("with-fm.md", "---\ntitle: FM\n---\n# Kept H1\n\nbody\n"),
    ]);
    let (graph, _) = parse(d.path());
    let body = |i: usize| match &graph.pages[i].body {
        PageBody::Outline(b) => b.len(),
        PageBody::Raw(_) => unreachable!("markdown pages are outlines"),
    };
    // `with-fm.md` sorts first: its H1 stays a block, the other's is gone.
    assert_eq!(titles(&graph), ["FM", "Real Title"]);
    assert_eq!(body(0), 1, "the H1 stays as a heading block");
    assert_eq!(body(1), 1, "only the paragraph is left");
}

#[test]
fn stem_is_the_title_fallback() {
    let (t, _) = prepared_titles(&[("notes/plain-prose.md", "just words\n")]);
    assert_eq!(t, ["plain-prose"]);
}

#[test]
fn dated_file_name_stays_a_named_page() {
    let d = tree(&[
        ("notes/2024-01-15.md", "x\n"),
        ("other/2024-01-15.md", "y\n"),
    ]);
    let (graph, report) = parse(d.path());
    assert_eq!(report.journals, 0);
    assert_eq!(
        titles(&graph),
        ["2024-01-15", "2024-01-15 (other)"],
        "two dated files from different folders stay two pages"
    );
    assert!(graph
        .pages
        .iter()
        .all(|p| matches!(p.name, PageName::Named(_))));
}

#[test]
fn colliding_titles_get_a_path_suffix_and_lex_smallest_keeps_bare_name() {
    let (t, report) = prepared_titles(&[
        ("README.md", "# README\n"),
        ("docs/README.md", "x\n"),
        ("guides/README.md", "x\n"),
    ]);
    assert_eq!(t, ["README", "README (docs)", "README (guides)"]);
    assert_eq!(report.slug_collisions, 2);
    assert!(report.warnings.iter().any(|w| w.page == "docs/README.md"));
}

#[test]
fn same_h1_in_two_folders_stays_distinct() {
    let (t, _) = prepared_titles(&[
        ("guides/setup.md", "# Setup\n"),
        ("notes/setup.md", "# Setup\n"),
    ]);
    assert_eq!(t, ["Setup", "Setup (notes)"]);
}

#[test]
fn case_only_differences_collide() {
    // Built in memory: a case-insensitive disk (APFS, NTFS) cannot hold
    // both files, and the policy is what is under test, not the disk.
    let notes: Vec<SourceNote> = ["Foo.md", "foo.md"]
        .into_iter()
        .map(|rel| SourceNote {
            path: Path::new("/src").join(rel),
            rel: rel.to_string(),
            text: "x\n".to_string(),
        })
        .collect();
    let mut report = ImportReport::new("markdown");
    let mut pages: Vec<_> = notes.iter().map(|n| prepare(n, &mut report)).collect();
    assign_unique_titles(&mut pages, &mut report);
    let t: Vec<_> = pages.iter().map(|p| p.title.clone()).collect();
    assert_eq!(t, ["Foo", "foo (foo.md)"]);
}

#[test]
fn collision_titles_are_unique_by_slug() {
    let (t, _) = prepared_titles(&[
        ("a/x.md", "# Same\n"),
        ("a/X.md", "# Same\n"),
        ("a/y.md", "# Same\n"),
        ("b/z.md", "# Same\n"),
        // A real page already named like a derived title.
        ("c/w.md", "# Same (b)\n"),
    ]);
    let mut slugs: Vec<String> = t.iter().map(|s| outl_md::slug::slugify(s)).collect();
    slugs.sort();
    slugs.dedup();
    assert_eq!(slugs.len(), t.len(), "{t:?}");
    assert!(
        t.contains(&"Same (b)".to_string()),
        "a real title is never taken: {t:?}"
    );
}

#[test]
fn nested_files_carry_a_path_property_and_root_files_do_not() {
    let d = tree(&[("top.md", "x\n"), ("a/b/deep.md", "x\n")]);
    let (graph, _) = parse(d.path());
    let path_of = |t: &str| {
        graph
            .pages
            .iter()
            .find(|p| p.name == PageName::Named(t.to_string()))
            .and_then(|p| {
                p.props
                    .iter()
                    .find(|(k, _)| k == "path")
                    .map(|(_, v)| v.clone())
            })
    };
    assert_eq!(path_of("deep"), Some("a/b".to_string()));
    assert_eq!(path_of("top"), None);
}

#[test]
fn malformed_frontmatter_is_restored_into_the_body() {
    let d = tree(&[("bad.md", "---\nkey: [unclosed\nother: 1\n---\n\nbody\n")]);
    let (graph, report) = parse(d.path());
    assert!(report
        .warnings
        .iter()
        .any(|w| w.detail.contains("malformed YAML")));
    let PageBody::Outline(blocks) = &graph.pages[0].body else {
        unreachable!("markdown pages are outlines");
    };
    // The fence comes back byte for byte, as its own block: read as
    // Markdown, `other: 1` over `---` would be a setext heading, and a
    // closing `---` glued to the last line would be neither.
    assert!(
        matches!(&blocks[0].content, BlockContent::Verbatim(v) if v == "---\nkey: [unclosed\nother: 1\n---"),
        "{:?}",
        blocks[0].content
    );
    assert_eq!(blocks.len(), 2, "the fence, then the body");
}

// --- literal escaping --------------------------------------------------

#[test]
fn hash_tokens_that_would_tag_are_wrapped_in_code_spans() {
    let e = escape_tags("see issue#12, #123 and #include for details");
    assert_eq!(e.text, "see issue`#12`, `#123` and `#include` for details");
    assert_eq!(e.wrapped, 3);
    assert_eq!(e.remaining, 0);
}

#[test]
fn csharp_and_rust_attributes_are_untouched() {
    for s in [
        "C# is nice",
        "#[derive(Debug)]",
        "## Heading",
        "# Heading",
        "a # b",
        "#",
    ] {
        let e = escape_tags(s);
        assert_eq!(e.text, s);
        assert_eq!(e.wrapped, 0);
    }
}

#[test]
fn urls_link_targets_and_code_spans_are_untouched() {
    for s in [
        "[x](#anchor)",
        "[x](docs/a.md#section)",
        "https://example.com/page#frag",
        "<https://example.com/#top>",
        "![img](pics/a.png#v2)",
        "`#already_code`",
    ] {
        let e = escape_tags(s);
        assert_eq!(e.text, s, "{s}");
        assert_eq!(e.wrapped, 0);
    }
}

#[test]
fn emphasis_around_a_tag_still_wraps_it() {
    let e = escape_tags("**#urgent** and _#later_");
    assert_eq!(e.text, "**`#urgent`** and _`#later`_");
}

#[test]
fn a_tag_inside_an_html_attribute_is_left_and_reported() {
    let e = escape_tags("<a href=\"#top\">top</a> and #real");
    assert_eq!(e.text, "<a href=\"#top\">top</a> and `#real`");
    assert_eq!(e.remaining, 1);
}

#[test]
fn escaped_text_parses_back_without_tags() {
    let src = "- issue#12 and #123 and #include and C# and #[derive(Debug)]\n";
    let escaped = escape_tags(src.trim_start_matches("- ").trim_end());
    let page = outl_md::parse(&format!("- {}\n", escaped.text));
    let text = &page.blocks[0].text;
    assert_eq!(text, &escaped.text);
    assert!(!outl_md::tag::text_contains_tag(text, "123"));
    assert!(!outl_md::tag::text_contains_tag(text, "include"));
    assert!(!outl_md::tag::text_contains_tag(text, "12"));
}

#[test]
fn wrapping_never_trades_a_literal_for_a_hidden_tag() {
    // The lone backtick pairs with the first added one and would expose
    // the second tag; the original text is kept instead.
    let e = escape_tags("a ` b #one #two");
    let tokens_have_tag = |t: &str| {
        outl_md::inline::tokenize(t)
            .iter()
            .any(|k| matches!(k, outl_md::inline::InlineTok::Tag { .. }))
    };
    if e.wrapped == 0 {
        assert_eq!(e.text, "a ` b #one #two");
        assert!(e.remaining > 0);
    } else {
        assert!(!tokens_have_tag(&e.text), "{}", e.text);
    }
}

#[test]
fn property_shaped_prose_parses_back_as_text() {
    // A prose line shaped like `key:: value` on a continuation line is
    // escaped by the renderer; on the first line it is plain block text.
    let d = tree(&[("p.md", "owner:: alice\nstatus:: draft\n\nnext:: bob\n")]);
    let (graph, _) = parse(d.path());
    let PageBody::Outline(blocks) = &graph.pages[0].body else {
        unreachable!("markdown pages are outlines");
    };
    assert_eq!(blocks.len(), 2);
    assert!(blocks.iter().all(|b| b.props.is_empty()));
}

// --- what outl reads in a docs file, pinned as findings -----------------

#[test]
fn double_bracket_text_is_a_page_ref_and_is_left_alone() {
    let e = escape_tags("see [[Setup]] and [[a/b]]");
    assert_eq!(e.text, "see [[Setup]] and [[a/b]]");
    let toks = outl_md::inline::tokenize(&e.text);
    let refs = toks
        .iter()
        .filter(|t| matches!(t, outl_md::inline::InlineTok::PageRef { .. }))
        .count();
    assert_eq!(
        refs, 2,
        "outl links `[[x]]` to page x; the importer keeps it"
    );
}

#[test]
fn double_paren_text_is_plain_unless_it_is_a_block_handle() {
    for plain in ["((x))", "((some words))", "((blk-zzzz))"] {
        assert!(
            !outl_md::inline::is_valid_block_handle(plain.trim_matches(['(', ')'])),
            "{plain}"
        );
    }
    assert!(outl_md::inline::is_valid_block_handle("blk-r6s4a1"));
}

#[test]
fn a_tag_inside_an_html_block_is_wrapped_or_counted_never_silent() {
    let dir = tree(&[(
        "README.md",
        "# Doc\n\n<p align=\"center\">\n  <a href=\"#install\">Install</a> see #123\n</p>\n",
    )]);
    let (graph, report) = parse(dir.path());
    let PageBody::Outline(blocks) = &graph.pages[0].body else {
        panic!("outline expected");
    };
    let html = format!("{:?}", blocks[0].content);
    assert!(html.contains("see `#123`"), "{html}");
    assert!(html.contains("href=\\\"#install\\\""), "{html}");
    assert_eq!(report.tags_kept_literal, 1);
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.page == "README.md" && w.detail.contains("remain tags")),
        "{:?}",
        report.warnings
    );
}

#[test]
fn a_tag_inside_code_is_kept_byte_for_byte_and_counted_never_silent() {
    // outl's tokenizer has no fence awareness, so `#include` in a fence
    // is a tag once imported. Wrapping it would change the code, so it
    // stays, and the page is warned by path.
    let dir = tree(&[(
        "c.md",
        "# C\n\n```c\n#include <stdio.h>\n```\n\n    #define X 1\n\n> ```\n> #pragma once\n> ```\n",
    )]);
    let (graph, report) = parse(dir.path());
    let PageBody::Outline(blocks) = &graph.pages[0].body else {
        panic!("outline expected");
    };
    let all = format!("{blocks:?}");
    assert!(all.contains("#include <stdio.h>"), "{all}");
    assert!(!all.contains("`#include`"), "{all}");
    assert_eq!(report.tags_kept_literal, 0);
    let warning = report
        .warnings
        .iter()
        .find(|w| w.page == "c.md" && w.detail.contains("remain tags"))
        .unwrap_or_else(|| panic!("{:?}", report.warnings));
    assert!(warning.detail.starts_with("3 "), "{}", warning.detail);
    assert!(warning.detail.contains("code"), "{}", warning.detail);
}
