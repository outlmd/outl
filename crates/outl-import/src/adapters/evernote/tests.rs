use super::*;
use crate::ir::{BlockContent, Inline, TaskState};

/// Convert one note body and return its blocks plus the report.
fn convert(enml: &str) -> (Vec<ImportBlock>, ImportReport) {
    let note = enex::Note {
        title: "N".to_string(),
        content: format!("<en-note>{enml}</en-note>"),
        ..Default::default()
    };
    let mut report = ImportReport::new("evernote");
    let titles = names::Titles::new(&[], &mut report);
    let blocks = blocks::convert(&note, &titles, &mut Vec::new(), &mut report);
    (blocks, report)
}

fn text(block: &ImportBlock) -> &str {
    match &block.content {
        BlockContent::Inline(t) => match t.as_slice() {
            [Inline::Text(s)] => s,
            [Inline::Text(_), Inline::Text(s)] => s,
            _ => "",
        },
        BlockContent::Verbatim(s) => s,
        BlockContent::Code { body, .. } => body,
    }
}

fn texts(enml: &str) -> Vec<String> {
    convert(enml)
        .0
        .iter()
        .map(|b| text(b).to_string())
        .collect()
}

#[test]
fn inline_formatting_becomes_markdown() {
    assert_eq!(
        texts(
            "<div><strong>a</strong> <em>b</em> <s>c</s> <code>d</code>\
             <br/><a href=\"https://x.y\">e</a>&nbsp;&amp;</div><div><br/></div>"
        ),
        ["**a** *b* ~~c~~ `d`\n[e](https://x.y) &"]
    );
    assert_eq!(texts("<div><b>a<br/>b</b></div>"), ["**a**\n**b**"]);
}

#[test]
fn spaces_at_the_edges_of_inline_elements_are_kept() {
    assert_eq!(
        texts("<div>foo<b> bar</b> a<i><s> b </s></i>c</div>"),
        ["foo **bar** a *~~b~~* c"]
    );
    assert_eq!(
        texts("<div>see<a href=\"https://x.y\"> site </a>now</div>"),
        ["see [site](https://x.y) now"]
    );
}

#[test]
fn a_link_around_blocks_keeps_its_target() {
    let (blocks, report) = convert("<a href=\"evernote:///view/1\"><div>Gone</div></a>");
    assert_eq!(text(&blocks[0]), "[Gone](evernote:///view/1)");
    assert_eq!(report.refs_unresolved, 1);
    assert_eq!(report.warnings.len(), 1);
    assert_eq!(
        texts("<a href=\"https://x.y\"><ul><li>a</li></ul></a>"),
        ["a", "https://x.y"]
    );
}

#[test]
fn table_content_outside_cells_is_kept_and_counted() {
    let (blocks, report) =
        convert("<table><caption>CAP</caption><tbody>loose<tr><td>a</td></tr></tbody></table>");
    let got: Vec<_> = blocks.iter().map(text).collect();
    assert_eq!(got[..2], ["CAP", "loose"]);
    assert!(got[2].starts_with("| a"));
    assert_eq!(report.tables_converted, 1);
    assert!(format!("{report:?}").contains("enml:caption"));
}

#[test]
fn every_heading_level_is_kept() {
    let (blocks, _) = convert("<h1>a</h1><h6>b</h6>");
    let levels: Vec<_> = blocks.iter().map(|b| b.heading).collect();
    assert_eq!(levels, [Some(1), Some(6)]);
}

#[test]
fn todos_after_a_break_split_blocks_and_midtext_stays_literal() {
    let (blocks, report) = convert(
        "<div><en-todo/>a<br/><b><en-todo checked=\"true\"/>b</b></div>\
         <div>c <en-todo/>d</div>",
    );
    let got: Vec<_> = blocks.iter().map(|b| (b.task, text(b))).collect();
    assert_eq!(
        got,
        [
            (Some(TaskState::Todo), "a"),
            (Some(TaskState::Done), "**b**"),
            (None, "c TODO d"),
        ]
    );
    assert_eq!(report.tasks_midtext_literal, 1);
}

#[test]
fn checklist_styles_and_ordered_lists() {
    let (blocks, _) = convert(
        "<ul style=\"--en-todo:true;\"><li style=\"--en-checked:true;\"><div>a</div></li>\
         <li><div>b</div></li></ul><ol><li>c</li><li>d<ul><li>e</li></ul></li></ol>",
    );
    assert_eq!(blocks[0].task, Some(TaskState::Done));
    assert_eq!(blocks[1].task, Some(TaskState::Todo));
    assert_eq!(text(&blocks[2]), "c");
    assert_eq!(text(&blocks[3].children[0]), "e");
}

#[test]
fn tables_fold_into_one_block_with_merged_cells() {
    let (blocks, report) = convert(
        "<table><tr><td rowspan=\"2\">a</td><td>b</td></tr><tr><td><div>c</div></td></tr></table>",
    );
    assert_eq!(blocks.len(), 1);
    let lines: Vec<String> = text(&blocks[0])
        .lines()
        .map(|l| l.replace(' ', ""))
        .collect();
    assert_eq!(lines[0], "|a|b|");
    assert_eq!(lines[2], "||c|");
    assert_eq!(report.tables_converted, 1);
}

#[test]
fn code_blocks_keep_their_whitespace() {
    assert_eq!(texts("<pre>  a\n  b</pre>"), ["  a\n  b"]);
    assert_eq!(
        texts(
            "<div style=\"-en-codeblock: true;\">\n<div>a</div>\n<div><br/></div>\n<div>b</div></div>"
        ),
        ["a\n\nb"]
    );
}

#[test]
fn unsupported_and_broken_markup_keeps_the_text() {
    let (blocks, report) = convert("<div><u>a</u> <blink>b</blink></div>");
    assert_eq!(text(&blocks[0]), "a b");
    assert_eq!(report.components_verbatim.len(), 2);

    let (blocks, report) = convert("<div>open");
    assert!(text(&blocks[0]).contains("<div>open"));
    assert_eq!(report.warnings.len(), 1);
}

#[test]
fn deep_nesting_is_flattened_without_losing_text() {
    let enml = format!("{}deep{}", "<div>".repeat(5000), "</div>".repeat(5000));
    assert_eq!(texts(&enml), ["deep"]);
}
