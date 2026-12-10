//! Structure stage: Markdown source → outline blocks.

use super::structure::{structure, TextKind};
use crate::ir::{BlockContent, ImportBlock, Inline, TaskState};
use crate::report::ImportReport;

fn text_of(b: &ImportBlock) -> String {
    let body = match &b.content {
        BlockContent::Inline(toks) => toks
            .iter()
            .map(|t| match t {
                Inline::Text(s) => s.clone(),
                other => format!("{other:?}"),
            })
            .collect::<String>(),
        BlockContent::Code { body, .. } => format!("<code>{body}"),
        BlockContent::Verbatim(s) => s.clone(),
    };
    match b.task {
        Some(TaskState::Done) => format!("DONE {body}"),
        Some(_) => format!("TODO {body}"),
        None => body,
    }
}

fn dump(blocks: &[ImportBlock], depth: usize, out: &mut Vec<String>) {
    for b in blocks {
        out.push(format!("{}{}", "  ".repeat(depth), text_of(b)));
        dump(&b.children, depth + 1, out);
    }
}

/// The outline as indented text, one line per block (multi-line block
/// text shows its newlines as `\n`).
fn outline(md: &str) -> Vec<String> {
    let mut report = ImportReport::new("markdown");
    let s = structure(md, &mut |t: &str, _| t.to_string(), &mut report);
    let mut out = Vec::new();
    dump(&s.blocks, 0, &mut out);
    out.iter().map(|l| l.replace('\n', "\\n")).collect()
}

#[test]
fn deeper_headings_nest_under_shallower() {
    let o = outline("# A\n\n## B\n\ntext b\n\n### C\n\n## D\n\ntext d\n\n# E\n");
    assert_eq!(
        o,
        [
            "# A",
            "  ## B",
            "    text b",
            "    ### C",
            "  ## D",
            "    text d",
            "# E"
        ]
    );
}

#[test]
fn a_skipped_heading_level_still_nests_under_the_closest_shallower() {
    let o = outline("# A\n\n#### Deep\n\nbody\n");
    assert_eq!(o, ["# A", "  #### Deep", "    body"]);
}

#[test]
fn paragraphs_are_one_block_each() {
    let o = outline("first line\nsecond line\n\nanother paragraph\n");
    assert_eq!(o, ["first line\\nsecond line", "another paragraph"]);
}

#[test]
fn setext_headings_become_atx_text() {
    let o = outline("Title\n=====\n\nSub\n---\n\nbody\n");
    assert_eq!(o, ["# Title", "  ## Sub", "    body"]);
}

#[test]
fn atx_closing_sequence_is_dropped_but_a_trailing_hash_word_is_kept() {
    let o = outline("## Closed ##\n\n## C#\n");
    assert_eq!(o, ["## Closed", "## C#"]);
}

#[test]
fn nested_bullet_and_ordered_lists_keep_depth() {
    let o = outline("- a\n  - b\n    1. one\n    2. two\n  - c\n- d\n");
    assert_eq!(o, ["a", "  b", "    1. one", "    2. two", "  c", "d"]);
}

#[test]
fn ordered_items_keep_their_marker() {
    let o = outline("1. first\n2) second\n");
    assert_eq!(o, ["1. first", "2) second"]);
}

#[test]
fn task_items_map_to_todo_and_done() {
    let mut report = ImportReport::new("markdown");
    let s = structure(
        "- [ ] open\n- [x] closed\n- [X] also closed\n- plain\n",
        &mut |t: &str, _| t.to_string(),
        &mut report,
    );
    let texts: Vec<String> = s.blocks.iter().map(text_of).collect();
    assert_eq!(
        texts,
        ["TODO open", "DONE closed", "DONE also closed", "plain"]
    );
    assert_eq!(report.tasks.get("TODO"), Some(&1));
    assert_eq!(report.tasks.get("DONE"), Some(&2));
}

#[test]
fn fenced_code_stays_byte_identical() {
    let md = "```rust\n#[derive(Debug)]\nstruct A;\n// a::b\n# comment\n\nfn x() {}\n```\n";
    let o = outline(md);
    assert_eq!(o.len(), 1);
    assert_eq!(
        o[0],
        "```rust\\n#[derive(Debug)]\\nstruct A;\\n// a::b\\n# comment\\n\\nfn x() {}\\n```"
    );
}

#[test]
fn tilde_fence_and_info_string_survive() {
    let o = outline("~~~python title=\"x\"\nprint(1)\n~~~\n");
    assert_eq!(o, ["~~~python title=\"x\"\\nprint(1)\\n~~~"]);
}

#[test]
fn fenced_code_inside_a_list_item_is_dedented_and_nested() {
    let o = outline("- step\n\n  ```sh\n  make\n  ```\n");
    assert_eq!(o, ["step", "  ```sh\\nmake\\n```"]);
}

#[test]
fn indented_code_becomes_a_fence() {
    let mut report = ImportReport::new("markdown");
    let s = structure(
        "para\n\n    let x = 1;\n    let y = 2;\n",
        &mut |t: &str, _| t.to_string(),
        &mut report,
    );
    assert_eq!(s.blocks.len(), 2);
    match &s.blocks[1].content {
        BlockContent::Code { lang, body } => {
            assert_eq!(lang, &None);
            assert_eq!(body, "let x = 1;\nlet y = 2;");
        }
        other => panic!("expected a fenced code block, got {other:?}"),
    }
}

#[test]
fn indented_code_holding_a_backtick_fence_switches_to_tildes() {
    let o = outline("para\n\n    ```\n    inner\n    ```\n");
    assert_eq!(o[1], "~~~\\n```\\ninner\\n```\\n~~~");
}

#[test]
fn table_quote_and_html_stay_one_block() {
    let md = "| a | b |\n|---|---|\n| 1 | 2 |\n\n> quoted\n> more\n\n<div>\n  raw\n</div>\n";
    let o = outline(md);
    assert_eq!(
        o,
        [
            "| a | b |\\n|---|---|\\n| 1 | 2 |",
            "> quoted\\n> more",
            "<div>\\n  raw\\n</div>"
        ]
    );
}

#[test]
fn lazy_continuation_stays_in_its_paragraph() {
    let o = outline("- item starts\ncontinues lazily\n- next\n");
    assert_eq!(o, ["item starts\\ncontinues lazily", "next"]);
}

#[test]
fn link_reference_definitions_are_not_dropped() {
    let o = outline("see [site][s]\n\n[s]: https://example.com\n");
    assert_eq!(o, ["see [site][s]", "[s]: https://example.com"]);
}

#[test]
fn thematic_break_is_kept() {
    let o = outline("above\n\n---\n\nbelow\n");
    assert_eq!(o, ["above", "---", "below"]);
}

#[test]
fn list_under_a_heading_nests_under_it() {
    let o = outline("## Steps\n\n- one\n- two\n");
    assert_eq!(o, ["## Steps", "  one", "  two"]);
}

#[test]
fn empty_and_blank_bodies_have_no_blocks() {
    assert!(outline("").is_empty());
    assert!(outline("\n\n  \n").is_empty());
}

#[test]
fn non_ascii_text_is_sliced_on_character_boundaries() {
    let o = outline("- ação São Paulo\n  - 日本語 `x`\n");
    assert_eq!(o, ["ação São Paulo", "  日本語 `x`"]);
}

#[test]
fn a_hundred_thousand_lines_structure_in_one_pass() {
    let md: String = (0..100_000).map(|i| format!("line {i}\n\n")).collect();
    let mut report = ImportReport::new("markdown");
    let s = structure(&md, &mut |t: &str, _| t.to_string(), &mut report);
    assert_eq!(s.count, 100_000);
}

#[test]
fn absurdly_deep_lists_do_not_overflow_the_stack() {
    let md = format!("{}x\n", "- ".repeat(5_000));
    let mut report = ImportReport::new("markdown");
    let s = structure(&md, &mut |t: &str, _| t.to_string(), &mut report);
    assert!(s.count >= 1);
}

#[test]
fn prose_hook_is_told_which_text_is_code_and_cannot_change_it() {
    let md = "para #a\n\n```\n#b\n```\n\n    #c\n\n<p>#d</p>\n\n> quote #e\n";
    let mut prose: Vec<String> = Vec::new();
    let mut code: Vec<String> = Vec::new();
    let mut report = ImportReport::new("markdown");
    let s = structure(
        md,
        &mut |t: &str, kind| {
            if kind == TextKind::Code {
                code.push(t.to_string());
            } else {
                prose.push(t.to_string());
            }
            // A hook that rewrites everything: code must come out as written.
            t.replace('#', "X")
        },
        &mut report,
    );
    assert_eq!(prose, ["para #a", "<p>#d</p>", "> quote #e"]);
    assert_eq!(code, ["```\n#b\n```", "#c\n"]);
    let stored = format!("{:?}", s.blocks);
    assert!(stored.contains("#b") && stored.contains("#c"), "{stored}");
}

#[test]
fn html_block_text_goes_through_the_prose_hook() {
    let mut report = ImportReport::new("markdown");
    let mut seen: Vec<String> = Vec::new();
    let md = "<p align=\"center\">\n  <a href=\"#install\">Install</a> see #123\n</p>\n";
    let s = structure(
        md,
        &mut |t: &str, _| {
            seen.push(t.to_string());
            t.replace("#123", "`#123`")
        },
        &mut report,
    );
    assert_eq!(seen.len(), 1);
    assert!(seen[0].contains("href=\"#install\""));
    let text = text_of(&s.blocks[0]);
    assert!(text.contains("see `#123`"), "{text}");
}

#[test]
fn lines_in_no_node_reach_the_hook_as_unparsed() {
    let mut report = ImportReport::new("markdown");
    let mut seen: Vec<(String, TextKind)> = Vec::new();
    let md = "# T\n\nbody\n\n[t]: #top\n[u]: x.png\n";
    structure(
        md,
        &mut |t: &str, k| {
            seen.push((t.to_string(), k));
            t.to_string()
        },
        &mut report,
    );
    assert_eq!(
        seen,
        [
            ("T".to_string(), TextKind::Prose),
            ("body".to_string(), TextKind::Prose),
            ("[t]: #top\n[u]: x.png".to_string(), TextKind::Unparsed),
        ]
    );
}
