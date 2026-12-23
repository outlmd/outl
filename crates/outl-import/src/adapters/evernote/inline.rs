//! Inline ENML into markdown.
//!
//! Output lines are separated by `\n`; an `<en-todo>` is written as a
//! marker character the block builder turns into a task.

use std::collections::HashMap;

use super::dom::{Element, Node};
use super::enex::{Note, Resource};
use super::names::Titles;
use crate::ir::{asset_placeholder, AssetRef, AssetSource, ASSET_PLACEHOLDER_PREFIX};
use crate::report::ImportReport;

pub(super) const TODO_MARK: char = '\u{1}';
pub(super) const DONE_MARK: char = '\u{2}';

/// What converting one note needs.
pub(super) struct Ctx<'a> {
    pub note: &'a Note,
    pub titles: &'a Titles,
    pub assets: &'a mut Vec<AssetRef>,
    pub report: &'a mut ImportReport,
    /// Resource hash → index in `assets`, for the ones already cited.
    pub cited: HashMap<String, usize>,
}

/// Elements that only group or style, with nothing to report.
const TRANSPARENT: &[&str] = &[
    "en-note", "div", "p", "span", "font", "center", "html", "body", "tbody", "thead", "tfoot",
    "tr", "td", "th", "colgroup", "col", "ul", "ol", "li", "table", "h1", "h2", "h3", "h4", "h5",
    "h6", "pre", "hr",
];

/// Elements that start on a line of their own.
pub(super) const BLOCK: &[&str] = &[
    "en-note",
    "div",
    "p",
    "center",
    "html",
    "body",
    "ul",
    "ol",
    "li",
    "table",
    "tbody",
    "thead",
    "tfoot",
    "tr",
    "td",
    "th",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "pre",
    "hr",
    "blockquote",
];

pub(super) fn render(nodes: &[Node], ctx: &mut Ctx<'_>) -> String {
    let mut out = String::new();
    for node in nodes {
        render_node(node, ctx, &mut out);
    }
    out
}

pub(super) fn render_node(node: &Node, ctx: &mut Ctx<'_>, out: &mut String) {
    let el = match node {
        Node::Text(text) => return push_collapsed(out, text),
        Node::Element(el) => el,
    };
    match el.tag.as_str() {
        "br" => out.push('\n'),
        "en-todo" => out.push(if el.attr("checked") == Some("true") {
            DONE_MARK
        } else {
            TODO_MARK
        }),
        "en-media" => out.push_str(&media(el, ctx)),
        "b" | "strong" => emphasis(el, "**", ctx, out),
        "i" | "em" => emphasis(el, "*", ctx, out),
        "del" | "s" | "strike" => emphasis(el, "~~", ctx, out),
        "code" => out.push_str(&code_span(el)),
        "a" => link(el, ctx, out),
        tag => {
            if !TRANSPARENT.contains(&tag) {
                ctx.report.count_component(&format!("enml:{tag}"));
            }
            let block = BLOCK.contains(&tag);
            if block && !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            for child in &el.children {
                render_node(child, ctx, out);
            }
            if block && !out.ends_with('\n') {
                out.push('\n');
            }
        }
    }
}

/// HTML whitespace rules: a run of spaces and newlines is one space.
fn push_collapsed(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            ' ' | '\t' | '\r' | '\n' => {
                if !out.is_empty() && !out.ends_with([' ', '\n']) {
                    out.push(' ');
                }
            }
            '\u{a0}' => out.push(' '),
            TODO_MARK | DONE_MARK => {}
            _ => out.push(ch),
        }
    }
}

/// Render the children of an inline element apart from `out`, keeping the
/// space they open with: in a fresh buffer it would be dropped and the
/// words around the element glued together.
fn render_apart(el: &Element, ctx: &mut Ctx<'_>, out: &mut String) -> String {
    let start = out.len();
    for child in &el.children {
        render_node(child, ctx, out);
    }
    out.split_off(start)
}

/// Markers go around the text of each line, never around its edge
/// spaces or its task marker: `** x**` is not bold.
fn emphasis(el: &Element, marker: &str, ctx: &mut Ctx<'_>, out: &mut String) {
    let inner = render_apart(el, ctx, out);
    let edge = |c: char| c == ' ' || c == TODO_MARK || c == DONE_MARK;
    for (i, line) in inner.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let core = line.trim_matches(edge);
        if core.is_empty() {
            out.push_str(line);
            continue;
        }
        let start = line.len() - line.trim_start_matches(edge).len();
        out.push_str(&line[..start]);
        out.push_str(marker);
        out.push_str(core);
        out.push_str(marker);
        out.push_str(&line[start + core.len()..]);
    }
}

/// The text under `el` as written, `<br>` as a newline.
pub(super) fn raw_text(el: &Element, out: &mut String) {
    // Whitespace between the line `<div>`s of a code block is layout.
    let has_lines = el
        .children
        .iter()
        .any(|c| matches!(c, Node::Element(e) if e.tag == "div"));
    for child in &el.children {
        match child {
            Node::Text(t) if has_lines && t.contains('\n') && t.trim().is_empty() => {}
            Node::Text(t) => out.push_str(&t.replace('\u{a0}', " ")),
            Node::Element(e) if e.tag == "br" => out.push('\n'),
            Node::Element(e) => {
                let line = e.tag == "div" || e.tag == "p";
                if line && !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                // `<div><br/></div>` is one empty line, not two.
                if line && matches!(e.children.as_slice(), [Node::Element(b)] if b.tag == "br") {
                    out.push('\n');
                    continue;
                }
                raw_text(e, out);
                if line && !out.ends_with('\n') {
                    out.push('\n');
                }
            }
        }
    }
}

fn code_span(el: &Element) -> String {
    let mut raw = String::new();
    raw_text(el, &mut raw);
    let code = raw.replace('\n', " ");
    if code.trim().is_empty() {
        code
    } else if code.contains('`') {
        format!("`` {code} ``")
    } else {
        format!("`{code}`")
    }
}

pub(super) fn link(el: &Element, ctx: &mut Ctx<'_>, out: &mut String) {
    let text = render_apart(el, ctx, out).replace('\n', " ");
    let label = text.trim();
    // The spaces at the edges stay outside the link.
    let before = &text[..text.len() - text.trim_start().len()];
    let after = if label.is_empty() {
        ""
    } else {
        &text[text.trim_end().len()..]
    };
    let Some(href) = el.attr("href").filter(|h| !h.is_empty()) else {
        out.push_str(&text);
        return;
    };
    let url = href
        .replace(' ', "%20")
        .replace('(', "%28")
        .replace(')', "%29");
    if href.starts_with("evernote:///") {
        let mut plain = String::new();
        raw_text(el, &mut plain);
        match ctx.titles.resolve(&plain) {
            Ok(title) => {
                ctx.report.refs_resolved += 1;
                out.push_str(&format!("{before}[[{title}]]{after}"));
                return;
            }
            Err(why) => {
                ctx.report.refs_unresolved += 1;
                ctx.report.warn(
                    &ctx.note.title,
                    format!("Evernote link `{label}` kept as written: {why}"),
                );
            }
        }
    }
    out.push_str(before);
    if label.contains(ASSET_PLACEHOLDER_PREFIX) {
        // An attachment cannot be a link label.
        out.push_str(&format!("{label} {url}"));
    } else if label.is_empty() || label == href {
        out.push_str(&url);
    } else {
        out.push_str(&format!("[{label}]({url})"));
    }
    out.push_str(after);
}

fn display_name(resource: &Resource) -> String {
    resource
        .file_name
        .as_deref()
        .unwrap_or("attachment")
        .replace(['|', '[', ']', '\n', '\r'], "_")
}

/// The placeholder for a resource, recording it on first use.
pub(super) fn cite(resource: &Resource, ctx: &mut Ctx<'_>) -> String {
    let name = display_name(resource);
    let mime = resource.mime.as_deref().unwrap_or("unknown type");
    let original = format!(
        "[Evernote attachment: {name}, {mime}, md5 {}]",
        resource.hash
    );
    let Some(bytes) = &resource.bytes else {
        ctx.report.assets_missing += 1;
        return original;
    };
    let idx = *ctx.cited.entry(resource.hash.clone()).or_insert_with(|| {
        ctx.assets.push(AssetRef {
            source: AssetSource::Inline {
                bytes: bytes.clone(),
                mime: resource.mime.clone(),
            },
            display_name: name,
            original,
        });
        ctx.assets.len() - 1
    });
    asset_placeholder(idx)
}

fn media(el: &Element, ctx: &mut Ctx<'_>) -> String {
    let hash = el.attr("hash").unwrap_or_default().to_ascii_lowercase();
    let note = ctx.note;
    if let Some(resource) = note
        .resources
        .iter()
        .find(|r| r.bytes.is_some() && r.hash == hash)
    {
        return cite(resource, ctx);
    }
    let mime = el.attr("type").unwrap_or("unknown type");
    ctx.report.assets_missing += 1;
    ctx.report.warn(
        &note.title,
        format!("no attachment matches md5 {hash} ({mime})"),
    );
    format!("[Evernote attachment: missing, {mime}, md5 {hash}]")
}
