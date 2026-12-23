//! ENML block structure into [`ImportBlock`]s.

use std::collections::HashMap;

use outl_md::table::{escape_cell, ColumnAlign, Table};

use super::dom::{self, Element, Node};
use super::enex::Note;
use super::inline::{self, Ctx, BLOCK, DONE_MARK, TODO_MARK};
use super::names::Titles;
use crate::ir::{AssetRef, BlockContent, ImportBlock, Inline, TaskState};
use crate::report::ImportReport;

/// Widest column span honored, so a bogus attribute cannot blow up a row.
const MAX_SPAN: usize = 100;

/// Convert one note's body, appending its attachments to `assets`.
pub(super) fn convert(
    note: &Note,
    titles: &Titles,
    assets: &mut Vec<AssetRef>,
    report: &mut ImportReport,
) -> Vec<ImportBlock> {
    let mut ctx = Ctx {
        note,
        titles,
        assets,
        report,
        cited: HashMap::new(),
    };
    let mut blocks = match dom::parse(&note.content) {
        Ok(root) => walk(&root.children, &mut ctx),
        Err(e) => {
            ctx.report.warn(
                &note.title,
                format!("unreadable note body ({e}), kept as a code block"),
            );
            vec![code(Some("xml"), note.content.trim())]
        }
    };
    // An attachment no `<en-media>` cites still belongs to the note.
    for resource in &note.resources {
        if resource.bytes.is_some() && !ctx.cited.contains_key(&resource.hash) {
            let link = inline::cite(resource, &mut ctx);
            blocks.push(text_block(link));
        }
    }
    blocks
}

fn text_block(text: String) -> ImportBlock {
    ImportBlock {
        content: BlockContent::Inline(vec![Inline::Text(text)]),
        ..Default::default()
    }
}

fn verbatim(text: String) -> ImportBlock {
    ImportBlock {
        content: BlockContent::Verbatim(text),
        ..Default::default()
    }
}

fn code(lang: Option<&str>, body: &str) -> ImportBlock {
    // A body holding a ``` line would close that fence early.
    if body.contains("```") {
        return verbatim(format!("~~~{}\n{body}\n~~~", lang.unwrap_or("")));
    }
    ImportBlock {
        content: BlockContent::Code {
            lang: lang.map(str::to_string),
            body: body.to_string(),
        },
        ..Default::default()
    }
}

fn heading_level(tag: &str) -> Option<u8> {
    match tag.as_bytes() {
        [b'h', n @ b'1'..=b'6'] => Some(n - b'0'),
        _ => None,
    }
}

fn has_block(el: &Element) -> bool {
    el.children.iter().any(|c| match c {
        Node::Element(e) => BLOCK.contains(&e.tag.as_str()) || has_block(e),
        Node::Text(_) => false,
    })
}

fn is_list(node: &Node) -> bool {
    matches!(node, Node::Element(e) if e.tag == "ul" || e.tag == "ol")
}

/// Sibling blocks for a run of nodes. Loose inline content between block
/// elements becomes a paragraph of its own.
fn walk(nodes: &[Node], ctx: &mut Ctx<'_>) -> Vec<ImportBlock> {
    let mut out = Vec::new();
    let mut loose = String::new();
    for node in nodes {
        match node {
            Node::Element(el)
                if BLOCK.contains(&el.tag.as_str()) || has_block(el) || el.tag == "pre" =>
            {
                paragraph(&std::mem::take(&mut loose), ctx, &mut out);
                element(el, ctx, &mut out);
            }
            _ => inline::render_node(node, ctx, &mut loose),
        }
    }
    paragraph(&loose, ctx, &mut out);
    out
}

fn element(el: &Element, ctx: &mut Ctx<'_>, out: &mut Vec<ImportBlock>) {
    let tag = el.tag.as_str();
    if let Some(level) = heading_level(tag) {
        let mut inner = Vec::new();
        let text = inline::render(&el.children, ctx).replace('\n', " ");
        paragraph(&text, ctx, &mut inner);
        if let Some(first) = inner.first_mut() {
            first.heading = Some(level);
        }
        out.append(&mut inner);
        return;
    }
    match tag {
        "ul" | "ol" => list(el, ctx, out),
        "table" => table(el, ctx, out),
        "hr" => out.push(verbatim("---".to_string())),
        "a" => block_link(el, ctx, out),
        _ if tag == "pre" || el.has_style("-en-codeblock:true") => {
            let mut body = String::new();
            inline::raw_text(el, &mut body);
            out.push(code(None, body.trim_matches('\n')));
        }
        _ => {
            if !BLOCK.contains(&tag) || tag == "blockquote" {
                ctx.report.count_component(&format!("enml:{tag}"));
            }
            out.extend(walk(&el.children, ctx));
        }
    }
}

/// Whether `el` holds nothing but text and lines of text.
fn only_lines(el: &Element) -> bool {
    el.children.iter().all(|c| match c {
        Node::Element(e) => {
            (matches!(e.tag.as_str(), "div" | "p") || !BLOCK.contains(&e.tag.as_str()))
                && !e.has_style("-en-codeblock:true")
                && only_lines(e)
        }
        Node::Text(_) => true,
    })
}

/// An `<a>` around block elements. Lines of text become the link label;
/// richer content keeps its blocks and the link follows on its own.
fn block_link(el: &Element, ctx: &mut Ctx<'_>, out: &mut Vec<ImportBlock>) {
    let mut text = String::new();
    if only_lines(el) {
        inline::link(el, ctx, &mut text);
    } else {
        out.extend(walk(&el.children, ctx));
        inline::link(&el.without_children(), ctx, &mut text);
    }
    paragraph(&text, ctx, out);
}

/// Split rendered inline text into blocks: a line opening with a task
/// marker starts a new one, any other line continues the current block.
fn paragraph(text: &str, ctx: &mut Ctx<'_>, out: &mut Vec<ImportBlock>) {
    let mut current: Option<(Option<TaskState>, Vec<String>)> = None;
    for line in text.split('\n') {
        let mut line = line.trim();
        let task = match line.chars().next() {
            Some(TODO_MARK) => Some(TaskState::Todo),
            Some(DONE_MARK) => Some(TaskState::Done),
            _ => None,
        };
        if task.is_some() {
            line = line[1..].trim_start();
        }
        let line = literal_marks(line, ctx);
        if task.is_some() {
            flush(current.take(), ctx, out);
            current = Some((task, vec![line]));
        } else if !line.is_empty() {
            current.get_or_insert_with(Default::default).1.push(line);
        }
    }
    flush(current, ctx, out);
}

fn flush(
    block: Option<(Option<TaskState>, Vec<String>)>,
    ctx: &mut Ctx<'_>,
    out: &mut Vec<ImportBlock>,
) {
    let Some((task, mut lines)) = block else {
        return;
    };
    lines.retain(|l| !l.is_empty());
    if let Some(state) = task {
        ctx.report.count_task(state.report_key());
    }
    let mut block = text_block(lines.join("\n"));
    block.task = task;
    out.push(block);
}

/// A checkbox in the middle of a line stays readable as its keyword.
fn literal_marks(line: &str, ctx: &mut Ctx<'_>) -> String {
    let mut out = String::with_capacity(line.len());
    for ch in line.chars() {
        let word = match ch {
            TODO_MARK => "TODO ",
            DONE_MARK => "DONE ",
            _ => {
                out.push(ch);
                continue;
            }
        };
        ctx.report.tasks_midtext_literal += 1;
        out.push_str(word);
    }
    out.trim_end().to_string()
}

fn list(el: &Element, ctx: &mut Ctx<'_>, out: &mut Vec<ImportBlock>) {
    let first = out.len();
    let checklist = el.has_style("--en-todo:true");
    let mut number = 0usize;
    for node in &el.children {
        match node {
            Node::Element(li) if li.tag == "li" => {
                number += 1;
                let prefix = (el.tag == "ol").then(|| format!("{number}. "));
                item(li, checklist, prefix, ctx, out, first);
            }
            // Evernote nests a list directly inside a list: it belongs
            // to the item above it.
            Node::Element(sub) if sub.tag == "ul" || sub.tag == "ol" => {
                if out.len() > first {
                    if let Some(parent) = out.last_mut() {
                        list(sub, ctx, &mut parent.children);
                        continue;
                    }
                }
                list(sub, ctx, out);
            }
            other => out.extend(walk(std::slice::from_ref(other), ctx)),
        }
    }
}

fn item(
    li: &Element,
    checklist: bool,
    prefix: Option<String>,
    ctx: &mut Ctx<'_>,
    out: &mut Vec<ImportBlock>,
    first: usize,
) {
    // The item's own text is everything up to its first nested list.
    let split = li
        .children
        .iter()
        .position(is_list)
        .unwrap_or(li.children.len());
    let (own, rest) = li.children.split_at(split);
    let mut blocks = walk(own, ctx).into_iter();
    let head = blocks.next();
    let had_head = head.is_some();
    let mut head = head.unwrap_or_default();
    head.children.extend(blocks);
    for node in rest {
        match node {
            Node::Element(sub) if is_list(node) => list(sub, ctx, &mut head.children),
            other => head.children.extend(walk(std::slice::from_ref(other), ctx)),
        }
    }
    if !had_head {
        // Only a nested list: hang it under the item above.
        if out.len() > first {
            if let Some(previous) = out.last_mut() {
                previous.children.append(&mut head.children);
                return;
            }
        }
        out.append(&mut head.children);
        return;
    }
    if checklist && head.task.is_none() {
        let state = if li.has_style("--en-checked:true") {
            TaskState::Done
        } else {
            TaskState::Todo
        };
        ctx.report.count_task(state.report_key());
        head.task = Some(state);
    }
    if let (Some(prefix), BlockContent::Inline(tokens)) = (prefix, &mut head.content) {
        tokens.insert(0, Inline::Text(prefix));
    }
    out.push(head);
}

/// The `<tr>`s of a table, not those of a table nested in a cell. What
/// sits outside any cell (a `<caption>`, loose text) goes to `stray`.
fn rows<'a>(el: &'a Element, out: &mut Vec<&'a Element>, stray: &mut Vec<&'a Node>) {
    for node in &el.children {
        match node {
            Node::Element(e) if e.tag == "tr" => {
                out.push(e);
                stray.extend(e.children.iter().filter(|c| !is_cell(c)));
            }
            Node::Element(e) if e.tag != "table" && holds_rows(e) => rows(e, out, stray),
            _ => stray.push(node),
        }
    }
}

fn is_cell(node: &Node) -> bool {
    matches!(node, Node::Element(e) if e.tag == "td" || e.tag == "th")
}

fn holds_rows(el: &Element) -> bool {
    el.children.iter().any(|c| match c {
        Node::Element(e) => e.tag == "tr" || (e.tag != "table" && holds_rows(e)),
        Node::Text(_) => false,
    })
}

/// One pipe table. A merged cell keeps its text in its first slot and
/// leaves the others empty.
fn table(el: &Element, ctx: &mut Ctx<'_>, out: &mut Vec<ImportBlock>) {
    let mut source = Vec::new();
    let mut stray = Vec::new();
    rows(el, &mut source, &mut stray);
    // Kept ahead of the table, where a caption reads.
    for node in stray {
        if matches!(node, Node::Text(t) if !t.trim().is_empty()) {
            ctx.report.count_component("enml:text outside a table cell");
        }
        out.extend(walk(std::slice::from_ref(node), ctx));
    }
    let mut grid: Vec<Vec<Option<String>>> = vec![Vec::new(); source.len()];
    for (r, row) in source.iter().enumerate() {
        let mut col = 0;
        for node in &row.children {
            let Node::Element(cell) = node else { continue };
            if cell.tag != "td" && cell.tag != "th" {
                continue;
            }
            while grid[r].get(col).is_some_and(Option::is_some) {
                col += 1;
            }
            let span = |name: &str| {
                cell.attr(name)
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .unwrap_or(1)
                    .clamp(1, MAX_SPAN)
            };
            let text = inline::render(&cell.children, ctx);
            let text = text
                .split('\n')
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            let mut text = escape_cell(&literal_marks(&text, ctx));
            let (wide, tall) = (span("colspan"), span("rowspan"));
            for slots in grid.iter_mut().skip(r).take(tall) {
                if slots.len() < col + wide {
                    slots.resize(col + wide, None);
                }
                for slot in &mut slots[col..col + wide] {
                    *slot = Some(std::mem::take(&mut text));
                }
            }
            col += wide;
        }
    }
    let mut lines = grid.into_iter().map(|row| {
        row.into_iter()
            .map(Option::unwrap_or_default)
            .collect::<Vec<_>>()
    });
    let Some(header) = lines.next() else { return };
    let table = Table {
        aligns: vec![ColumnAlign::None; header.len()],
        header,
        rows: lines.collect(),
    };
    ctx.report.tables_converted += 1;
    let md = outl_md::render_table(&table);
    out.push(verbatim(md.trim_end_matches('\n').to_string()));
}
