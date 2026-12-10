//! Plain Markdown adapter (a folder of ordinary `.md` files).
//!
//! For a docs tree, not an outliner export: READMEs, guides, a `docs/`
//! folder. The Obsidian and Logseq adapters read dialects, so a prose
//! `key:: value` line becomes a property and a `#word` becomes a tag;
//! here both stay literal text. Policy, in one place:
//!
//! - **Source** is only read. Every `.md` / `.markdown` under the folder,
//!   in sorted order; dot directories, `node_modules` and `target` are
//!   not entered; symlinks are not followed; any other file is counted in
//!   one aggregate warning (a file a note links to is still pulled into
//!   `assets/`). See `discover`.
//! - **Title**: frontmatter `title`, else the leading `# H1` (cut from the
//!   body only when it becomes the title), else the file stem. A dated
//!   file name (`2024-01-15.md`) stays a **named page**: in a docs tree
//!   it is a document, and routing it to `journals/` would merge two
//!   `2024-01-15.md` from different folders into one day. See `names`.
//! - **Collisions**: files that would share a page (many `README.md`, one
//!   H1 in two folders, `Foo.md` next to `foo.md`) keep distinct titles
//!   and files: the lex-smallest path keeps the bare title, the others
//!   read `Title (folder)`. See `names::assign_unique_titles`.
//! - **Structure**: a `PageBody::Outline`, because the renderer owns
//!   the escaping that keeps a prose `key:: value` continuation line text
//!   (a `PageBody::Raw` body would hand it to outl's permissive parser,
//!   which lifts it into a property). See `structure`.
//! - **Literal `#word`**: wrapped in a code span. See `literal`.
//! - **Frontmatter**: Obsidian's policy, one implementation, reused.
//! - **Assets**: relative images and files resolve against the note's own
//!   directory. A link to another note stays a link.
//! - **Nested folders** become a `path::` page property, as in Obsidian.
//!
//! `detect()` is always `false`: any folder can hold `.md` files, so
//! `outl import auto` must never pick this adapter on its own.

mod discover;
mod literal;
mod names;
mod structure;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_gaps;
#[cfg(test)]
mod tests_structure;

use crate::adapter::{ImportError, SourceAdapter};
use crate::adapters::asset_scan::{scan_assets_where, scan_definition_where};
use crate::ir::{BlockContent, ImportBlock, ImportGraph, ImportPage, PageBody, PageName};
use crate::report::ImportReport;
use std::cell::Cell;
use std::path::{Component, Path};
use structure::TextKind;

/// The plain Markdown adapter.
pub struct MarkdownAdapter;

impl SourceAdapter for MarkdownAdapter {
    fn id(&self) -> &'static str {
        "markdown"
    }

    /// Never auto-detected: see the module doc.
    fn detect(_src: &Path) -> bool {
        false
    }

    fn parse(&self, src: &Path, report: &mut ImportReport) -> Result<ImportGraph, ImportError> {
        if !src.is_dir() {
            return Err(ImportError::Parse(format!(
                "markdown source must be a directory of .md files (got {})",
                src.display()
            )));
        }
        let notes = discover::discover(src, report)?;
        if notes.is_empty() {
            report.warn("(graph)", "no .md or .markdown files found");
        }
        let mut prepared: Vec<_> = notes.iter().map(|n| names::prepare(n, report)).collect();
        names::assign_unique_titles(&mut prepared, report);

        // The root the adapter may read under; if it cannot be resolved the
        // lexical check still holds and the symlink check is skipped.
        let root = std::fs::canonicalize(src).unwrap_or_else(|_| src.to_path_buf());
        let mut graph = ImportGraph::default();
        let mut tags_unresolved = 0usize;
        for page in prepared {
            tags_unresolved += convert(page, &root, &mut graph, report);
        }
        if report.tags_kept_literal > 0 || tags_unresolved > 0 {
            report.warn(
                "(graph)",
                format!(
                    "{} `#word` tokens in prose were wrapped in code spans so they stay text, \
                     not tags{}",
                    report.tags_kept_literal,
                    if tags_unresolved > 0 {
                        format!(
                            "; {tags_unresolved} more sit inside code, inline HTML or next to a \
                             stray backtick and remain tags"
                        )
                    } else {
                        String::new()
                    }
                ),
            );
        }
        Ok(graph)
    }
}

/// Structure one note into a page. Returns the tags that could not be
/// kept literal.
fn convert(
    page: names::Prepared<'_>,
    root: &Path,
    graph: &mut ImportGraph,
    report: &mut ImportReport,
) -> usize {
    let note_dir = page.note.path.parent().unwrap_or(Path::new("."));
    let rel_dir = page.note.rel.rsplit_once('/').map_or("", |(dir, _)| dir);
    let outside = Cell::new(0usize);
    // The one policy for which link targets are files to own: not a note,
    // and not a path that leaves the source folder.
    let wanted = |target: &str| {
        if links_to_a_note(target) {
            return false;
        }
        let inside = inside_source(rel_dir, target, note_dir, root);
        if !inside {
            outside.set(outside.get() + 1);
        }
        inside
    };
    let mut wrapped = 0usize;
    let mut remaining = 0usize;
    // The prose hook: escape tags first (they sit in prose, never in a
    // link target), then pull referenced files in. Lines in no node are
    // read one by one as definitions first, because a definition's target
    // is a path and the tag escape must not touch it.
    let mut prose = |text: &str, kind: TextKind| -> String {
        let mut escape = |t: &str| {
            let escaped = literal::escape_tags(t);
            wrapped += escaped.wrapped;
            remaining += escaped.remaining;
            escaped.text
        };
        match kind {
            TextKind::Prose => {
                let text = escape(text);
                scan_assets_where(&text, note_dir, &mut graph.assets, wanted)
            }
            TextKind::Unparsed => text
                .split('\n')
                .map(|line| {
                    scan_definition_where(line, note_dir, &mut graph.assets, wanted, &mut escape)
                        .unwrap_or_else(|| {
                            let line = escape(line);
                            scan_assets_where(&line, note_dir, &mut graph.assets, wanted)
                        })
                })
                .collect::<Vec<_>>()
                .join("\n"),
            TextKind::Code => {
                remaining += literal::count_tags(text);
                text.to_string()
            }
        }
    };
    let structured = structure::structure(&page.body, &mut prose, report);
    let mut blocks = structured.blocks;
    let mut count = structured.count;
    if let Some(fence) = page.restored {
        remaining += literal::count_tags(&fence);
        blocks.insert(
            0,
            ImportBlock {
                content: BlockContent::Verbatim(fence),
                ..ImportBlock::default()
            },
        );
        count += 1;
    }
    // The page itself was counted by `discover`; this adds its blocks.
    report.count_source(0, count);
    report.tags_kept_literal += wrapped;
    if outside.get() > 0 {
        report.warn(
            &page.note.rel,
            format!(
                "{} asset link(s) point outside the source folder and were not read; \
                 kept as written",
                outside.get()
            ),
        );
    }
    if remaining > 0 {
        report.warn(
            &page.note.rel,
            format!(
                "{remaining} `#word` tokens remain tags (inside code, inline HTML or \
                 beside a stray backtick)"
            ),
        );
    }

    let mut props = page.props;
    if let Some(parent) = page.note.rel.rsplit_once('/').map(|(p, _)| p.to_string()) {
        props.push(("path".to_string(), parent));
    }
    graph.pages.push(ImportPage {
        stem_override: Some(outl_md::slug::slugify(&page.title)),
        name: PageName::Named(page.title),
        props,
        body: PageBody::Outline(blocks),
        created: None,
        edited: None,
        source_uid: None,
    });
    remaining
}

/// A relative link to another Markdown note, with or without an anchor.
fn links_to_a_note(target: &str) -> bool {
    let path = target.split(['#', '?']).next().unwrap_or(target).trim();
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown")
}

/// Whether `target`, relative to the note, stays under the source folder.
/// A lexical check first (no IO: a `..` that climbs above the root, an
/// absolute path), then a symlink check on a file that exists, so a link
/// planted inside the source cannot make the importer read outside it.
fn inside_source(rel_dir: &str, target: &str, note_dir: &Path, root: &Path) -> bool {
    let mut depth = rel_dir.split('/').filter(|s| !s.is_empty()).count();
    let mut path = note_dir.to_path_buf();
    for comp in Path::new(target).components() {
        match comp {
            Component::Normal(name) => {
                depth += 1;
                path.push(name);
            }
            Component::ParentDir => {
                let Some(up) = depth.checked_sub(1) else {
                    return false;
                };
                depth = up;
                path.pop();
            }
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    // A file that does not exist is reported missing by emit; nothing is read.
    std::fs::canonicalize(&path).map_or(true, |real| real.starts_with(root))
}
