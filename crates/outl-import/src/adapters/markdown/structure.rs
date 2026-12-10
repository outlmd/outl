//! Markdown source → outline blocks.
//!
//! comrak parses the document so setext headings, indented code, HTML
//! blocks, nested lists and lazy continuation are read the CommonMark
//! way; this module then walks that tree and slices the *source* text by
//! the node positions, so what lands in a block is what the author wrote
//! and not a re-rendering of it.
//!
//! The shape:
//!
//! - a heading is a block, and everything after it (paragraphs, lists,
//!   code, tables, quotes) nests under it until a heading of the same or
//!   a shallower level closes it;
//! - every paragraph is one block;
//! - a list item is a block, its nested content its children. An ordered
//!   item keeps its `1.` marker in the text (outl has no ordered list),
//!   and a task item becomes a `TODO` / `DONE` block;
//! - a fenced code block, a table, a block quote, an HTML block and a
//!   thematic break are each one block holding their source lines;
//! - an indented code block becomes a fenced one (outl only has fences);
//! - a line comrak consumed into no node (a link reference definition,
//!   `[x]: https://...`) becomes a paragraph block rather than vanishing;
//!   it reaches the prose hook as [`TextKind::Unparsed`], so a `#word` in
//!   it is not a tag and a local file it names is still pulled in.
//!
//! The heading marker stays in the block text (`## Title`), as the
//! Logseq adapter does it, because whether outl renders a heading block
//! as a heading is still open (issue 640). When that lands, the marker is
//! what a later pass would read.

use crate::ir::{BlockContent, ImportBlock, Inline, TaskState};
use crate::report::ImportReport;
use comrak::nodes::{AstNode, ListType, NodeValue};
use comrak::{parse_document, Arena, Options};

/// Lists deeper than this are kept as their source text in one block,
/// so a hostile `- - - - ...` cannot exhaust the stack.
const MAX_DEPTH: usize = 64;

/// The blocks of one note and how many there are, counted depth first.
pub(super) struct Structured {
    pub blocks: Vec<ImportBlock>,
    pub count: usize,
}

/// What the text handed to the prose hook is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TextKind {
    /// Text comrak parsed into a node: a paragraph, heading, table, quote
    /// or HTML block.
    Prose,
    /// Lines comrak put in no node (link reference definitions). The
    /// hook may read each line as a definition.
    Unparsed,
    /// Code (a fence, an indented block, a code line inside a quote). It
    /// is stored byte for byte whatever the hook returns; the hook only
    /// gets to count what outl's tokenizer would still tag in it.
    Code,
}

/// Turn a Markdown body into outline blocks. `prose` runs on every piece
/// of text a reader would read as prose and returns the text to store:
/// the adapter hangs the literal-tag escape and the asset scan there. It
/// also sees code, as [`TextKind::Code`], whose text is kept as written.
pub(super) fn structure(
    body: &str,
    prose: &mut dyn FnMut(&str, TextKind) -> String,
    report: &mut ImportReport,
) -> Structured {
    let mut options = Options::default();
    options.extension.table = true;
    options.extension.tasklist = true;
    let arena = Arena::new();
    let root = parse_document(&arena, body, &options);
    let mut ctx = Ctx {
        lines: body.split('\n').collect(),
        prose,
        report,
        depth: 0,
    };
    let kids: Vec<&AstNode> = root.children().collect();
    let end = ctx.lines.len();
    let blocks = ctx.blocks_of(&kids, 0, end, true);
    let count = blocks.iter().map(ImportBlock::subtree_len).sum();
    Structured { blocks, count }
}

struct Ctx<'a, 'p> {
    lines: Vec<&'a str>,
    prose: &'p mut dyn FnMut(&str, TextKind) -> String,
    report: &'p mut ImportReport,
    depth: usize,
}

/// `(start line, start column, end line)`, all 1-based.
fn pos(node: &AstNode) -> (usize, usize, usize) {
    let p = node.data.borrow().sourcepos;
    (p.start.line, p.start.column, p.end.line)
}

/// Nests blocks under the heading that precedes them.
#[derive(Default)]
struct Nester {
    root: Vec<ImportBlock>,
    open: Vec<(u8, ImportBlock)>,
}

impl Nester {
    fn push(&mut self, block: ImportBlock) {
        match self.open.last_mut() {
            Some((_, h)) => h.children.push(block),
            None => self.root.push(block),
        }
    }

    fn push_heading(&mut self, level: u8, block: ImportBlock) {
        while self.open.last().is_some_and(|(l, _)| *l >= level) {
            self.close_top();
        }
        self.open.push((level, block));
    }

    fn close_top(&mut self) {
        if let Some((_, done)) = self.open.pop() {
            self.push(done);
        }
    }

    fn finish(mut self) -> Vec<ImportBlock> {
        while !self.open.is_empty() {
            self.close_top();
        }
        self.root
    }
}

impl<'a> Ctx<'a, '_> {
    fn line(&self, n: usize) -> &'a str {
        n.checked_sub(1)
            .and_then(|i| self.lines.get(i).copied())
            .unwrap_or("")
    }

    /// Blocks for `nodes`, which sit between source line `after` (exclusive)
    /// and `end` (inclusive). `nest` turns headings into nesting levels;
    /// inside a list item a heading is just a block.
    fn blocks_of<'n>(
        &mut self,
        nodes: &[&'n AstNode<'n>],
        after: usize,
        end: usize,
        nest: bool,
    ) -> Vec<ImportBlock> {
        let mut nester = Nester::default();
        let mut covered = after;
        for node in nodes {
            let (start, _, last) = pos(node);
            for gap in self.gap_blocks(covered + 1, start.saturating_sub(1)) {
                nester.push(gap);
            }
            let heading = match &node.data.borrow().value {
                NodeValue::Heading(h) => Some(h.level),
                _ => None,
            };
            match heading {
                Some(level) if nest => nester.push_heading(level, self.heading(node)),
                _ => {
                    for block in self.convert(node) {
                        nester.push(block);
                    }
                }
            }
            covered = covered.max(last);
        }
        for gap in self.gap_blocks(covered + 1, end) {
            nester.push(gap);
        }
        nester.finish()
    }

    /// Non-blank source lines in `from..=to` that no node covers. comrak
    /// swallows link reference definitions into no node, and dropping them
    /// would be silent loss, so each run of them is kept as text, through
    /// the prose hook: a definition's `#top` must not become a tag, and a
    /// local file it names is an asset like any other.
    fn gap_blocks(&mut self, from: usize, to: usize) -> Vec<ImportBlock> {
        let mut out = Vec::new();
        let mut run: Vec<&str> = Vec::new();
        for n in from..=to {
            let l = self.line(n).trim();
            if l.is_empty() {
                self.flush_gap(&mut run, &mut out);
            } else {
                run.push(l);
            }
        }
        self.flush_gap(&mut run, &mut out);
        out
    }

    fn flush_gap(&mut self, run: &mut Vec<&str>, out: &mut Vec<ImportBlock>) {
        if !run.is_empty() {
            out.push(text_block((self.prose)(
                &run.join("\n"),
                TextKind::Unparsed,
            )));
            run.clear();
        }
    }

    fn convert<'n>(&mut self, node: &'n AstNode<'n>) -> Vec<ImportBlock> {
        if self.depth >= MAX_DEPTH {
            return vec![text_block(self.raw(node))];
        }
        let value = node.data.borrow().value.clone();
        match value {
            NodeValue::Paragraph => vec![text_block(self.paragraph(node, false))],
            NodeValue::List(_) => {
                self.depth += 1;
                let items: Vec<&AstNode> = node.children().collect();
                let out = items.iter().map(|i| self.item(i)).collect();
                self.depth -= 1;
                out
            }
            NodeValue::Heading(_) => vec![self.heading(node)],
            NodeValue::CodeBlock(cb) if cb.fenced => {
                let raw = self.raw(node);
                (self.prose)(&raw, TextKind::Code);
                vec![verbatim(raw)]
            }
            NodeValue::CodeBlock(cb) => {
                (self.prose)(&cb.literal, TextKind::Code);
                vec![indented_code(&cb.literal)]
            }
            // An HTML block still reaches outl's tokenizer, so a `#123` in
            // its text (or a `href="#top"`) would be a tag: it goes through
            // the prose hook, which wraps what it can and counts the rest.
            NodeValue::Table(_) | NodeValue::BlockQuote | NodeValue::HtmlBlock(_) => {
                vec![verbatim(self.prose_slice(node))]
            }
            _ => vec![verbatim(self.raw(node))],
        }
    }

    /// A paragraph's lines, cut at the node's own column on the first
    /// line and de-indented after it (indentation and lazy continuation
    /// carry no meaning inside a paragraph).
    fn paragraph<'n>(&mut self, node: &'n AstNode<'n>, task: bool) -> String {
        let (start, col, end) = pos(node);
        let mut text = String::new();
        for (k, n) in (start..=end).enumerate() {
            let raw = self.line(n);
            let seg = if k == 0 {
                from_col(raw, col)
            } else {
                raw.trim_start()
            };
            if k > 0 {
                text.push('\n');
            }
            text.push_str(seg.trim_end());
        }
        let text = if task { strip_checkbox(&text) } else { &text };
        (self.prose)(text, TextKind::Prose)
    }

    /// ATX or setext heading → `#`-prefixed text (see the module doc).
    fn heading<'n>(&mut self, node: &'n AstNode<'n>) -> ImportBlock {
        let (start, col, end) = pos(node);
        let (level, setext) = match &node.data.borrow().value {
            NodeValue::Heading(h) => (h.level, h.setext),
            _ => (1, false),
        };
        let content = if setext {
            // The last line is the `===` / `---` underline.
            (start..end)
                .map(|n| self.line(n).trim())
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            atx_content(from_col(self.line(start), col), level)
        };
        let content = (self.prose)(&content, TextKind::Prose);
        let marker = "#".repeat(usize::from(level));
        text_block(format!("{marker} {content}").trim_end().to_string())
    }

    fn item<'n>(&mut self, item: &'n AstNode<'n>) -> ImportBlock {
        let (start, col, end) = pos(item);
        let task = match &item.data.borrow().value {
            NodeValue::TaskItem(t) => Some(if t.symbol.is_some() {
                TaskState::Done
            } else {
                TaskState::Todo
            }),
            _ => None,
        };
        if let Some(state) = task {
            self.report.count_task(state.report_key());
        }
        let ordered = item.parent().is_some_and(|p| {
            matches!(&p.data.borrow().value, NodeValue::List(l) if l.list_type == ListType::Ordered)
        });
        let marker = ordered
            .then(|| ordered_marker(from_col(self.line(start), col)))
            .flatten();

        let kids: Vec<&AstNode> = item.children().collect();
        let first_is_paragraph = kids
            .first()
            .is_some_and(|k| matches!(k.data.borrow().value, NodeValue::Paragraph));
        let (text, rest, after) = match kids.first() {
            Some(p) if first_is_paragraph => {
                (self.paragraph(p, task.is_some()), &kids[1..], pos(p).2)
            }
            _ => (String::new(), &kids[..], start),
        };
        let text = match marker {
            Some(m) if text.is_empty() => m,
            Some(m) => format!("{m} {text}"),
            None => text,
        };
        let children = self.blocks_of(rest, after, end, false);
        ImportBlock {
            content: BlockContent::Inline(vec![Inline::Text(text)]),
            children,
            task,
            ..ImportBlock::default()
        }
    }

    /// The node's source lines, first cut at its column and the rest
    /// de-indented by it, each without trailing whitespace.
    fn raw<'n>(&self, node: &'n AstNode<'n>) -> String {
        self.slice(node)
            .into_iter()
            .map(|l| l.trim_end().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn slice<'n>(&self, node: &'n AstNode<'n>) -> Vec<&'a str> {
        let (start, col, end) = pos(node);
        let indent = col.saturating_sub(1);
        (start..=end)
            .enumerate()
            .map(|(k, n)| {
                let raw = self.line(n);
                if k == 0 {
                    from_col(raw, col)
                } else {
                    strip_indent(raw, indent)
                }
            })
            .collect()
    }

    /// A table or block quote: the source lines, with the prose hook run
    /// over every stretch that is not inside a fenced or indented code
    /// block nested in it (a quote can hold one).
    fn prose_slice<'n>(&mut self, node: &'n AstNode<'n>) -> String {
        let (start, _, _) = pos(node);
        let code: Vec<(usize, usize)> = node
            .descendants()
            .filter(|d| matches!(d.data.borrow().value, NodeValue::CodeBlock(_)))
            .map(|d| {
                let (s, _, e) = pos(d);
                (s, e)
            })
            .collect();
        let lines = self.slice(node);
        let mut out: Vec<String> = Vec::with_capacity(lines.len());
        let mut run: Vec<&str> = Vec::new();
        for (k, l) in lines.iter().enumerate() {
            let n = start + k;
            if code.iter().any(|&(s, e)| (s..=e).contains(&n)) {
                self.flush_run(&mut run, &mut out);
                (self.prose)(l, TextKind::Code);
                out.push(l.trim_end().to_string());
            } else {
                run.push(l.trim_end());
            }
        }
        self.flush_run(&mut run, &mut out);
        out.join("\n")
    }

    fn flush_run(&mut self, run: &mut Vec<&str>, out: &mut Vec<String>) {
        if !run.is_empty() {
            out.push((self.prose)(&run.join("\n"), TextKind::Prose));
            run.clear();
        }
    }
}

fn text_block(text: String) -> ImportBlock {
    ImportBlock {
        content: BlockContent::Inline(vec![Inline::Text(text)]),
        ..ImportBlock::default()
    }
}

fn verbatim(text: String) -> ImportBlock {
    ImportBlock {
        content: BlockContent::Verbatim(text),
        ..ImportBlock::default()
    }
}

/// An indented code block, as a fence. When its body holds a line that
/// would close the fence early, the other fence character is used.
fn indented_code(literal: &str) -> ImportBlock {
    let body = literal.trim_end_matches('\n');
    let has = |marker: &str| body.lines().any(|l| l.trim_start().starts_with(marker));
    if has("```") && !has("~~~") {
        return verbatim(format!("~~~\n{body}\n~~~"));
    }
    ImportBlock {
        content: BlockContent::Code {
            lang: None,
            body: body.to_string(),
        },
        ..ImportBlock::default()
    }
}

/// `line` from 1-based byte column `col`; the whole trimmed line when the
/// column is not a character boundary.
fn from_col(line: &str, col: usize) -> &str {
    line.get(col.saturating_sub(1)..)
        .unwrap_or_else(|| line.trim_start())
}

/// Drop up to `n` leading whitespace characters.
fn strip_indent(line: &str, n: usize) -> &str {
    let mut cut = 0;
    for (count, (i, c)) in line.char_indices().enumerate() {
        if count == n || !c.is_whitespace() {
            return &line[i..];
        }
        cut = i + c.len_utf8();
    }
    &line[cut..]
}

/// The text of an ATX heading line without its marker and closing
/// sequence (`## Title ##` → `Title`; `## C#` keeps its `#`).
fn atx_content(line: &str, level: u8) -> String {
    let rest = line
        .trim_start()
        .get(usize::from(level)..)
        .unwrap_or("")
        .trim();
    let without_closing = rest.trim_end_matches('#');
    if without_closing.is_empty() {
        return String::new();
    }
    if without_closing.ends_with(char::is_whitespace) {
        return without_closing.trim_end().to_string();
    }
    rest.to_string()
}

/// `1.` or `2)` at the start of an item's source line.
fn ordered_marker(line: &str) -> Option<String> {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let delim = line.get(digits..)?.chars().next()?;
    (digits > 0 && (delim == '.' || delim == ')')).then(|| line[..digits + 1].to_string())
}

/// A task item's `[ ] ` / `[x] ` prefix, when comrak left it in the text.
fn strip_checkbox(text: &str) -> &str {
    let t = text.trim_start();
    for open in ["[ ]", "[x]", "[X]"] {
        if let Some(rest) = t.strip_prefix(open) {
            return rest.trim_start();
        }
    }
    text
}
