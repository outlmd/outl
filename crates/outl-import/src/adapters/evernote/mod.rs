//! Evernote `.enex` exports.
//!
//! One `.enex` file is one notebook (`notebook::`, the file stem); inside
//! a directory, the subfolder holding it is its stack (`stack::`).
//!
//! Policy:
//!
//! - **Notes are never merged.** Titles repeat freely in Evernote, so a
//!   repeated title gets a suffixed page (`names`) instead of the
//!   emitter's same-slug merge.
//! - **Links are only converted when unambiguous.** An `evernote:///`
//!   link becomes `[[Page]]` when exactly one note has the link's text as
//!   title, and is kept as written otherwise.
//! - **Nothing is dropped silently.** What ENML can say and outl cannot
//!   keeps its text and is counted in the report.
//!
//! Attachments travel in memory ([`AssetSource::Inline`]), so no temp
//! file is written; a very large export is held in RAM until emit.
//!
//! [`AssetSource::Inline`]: crate::ir::AssetSource::Inline

mod blocks;
mod dom;
mod enex;
mod inline;
mod names;
#[cfg(test)]
mod tests;

use std::path::Path;

use crate::ir::{ImportBlock, ImportGraph, ImportPage, PageBody, PageName};
use crate::report::ImportReport;
use crate::{ImportError, ImportOptions, SourceAdapter};

/// Importer for Evernote `.enex` exports.
pub struct EvernoteAdapter;

impl SourceAdapter for EvernoteAdapter {
    fn id(&self) -> &'static str {
        "evernote"
    }

    fn detect(src: &Path) -> bool {
        enex::detect(src)
    }

    fn parse(&self, src: &Path, report: &mut ImportReport) -> Result<ImportGraph, ImportError> {
        self.parse_with(src, &ImportOptions::default(), report)
    }

    fn parse_with(
        &self,
        src: &Path,
        opts: &ImportOptions,
        report: &mut ImportReport,
    ) -> Result<ImportGraph, ImportError> {
        let notes = enex::read(src, opts.import_assets, report)?;
        // Every title is known before any body is converted: a link may
        // point at a note that comes later.
        let titles = names::Titles::new(&notes, report);
        let mut graph = ImportGraph::default();
        for (note, title) in notes.iter().zip(titles.assigned()) {
            let blocks = blocks::convert(note, &titles, &mut graph.assets, report);
            report.count_source(1, blocks.iter().map(ImportBlock::subtree_len).sum());
            graph.pages.push(page(note, title, blocks));
        }
        Ok(graph)
    }
}

fn page(note: &enex::Note, title: &str, blocks: Vec<ImportBlock>) -> ImportPage {
    let mut props = vec![
        ("source".to_string(), "evernote".to_string()),
        ("notebook".to_string(), note.notebook.clone()),
    ];
    if let Some(stack) = &note.stack {
        props.push(("stack".to_string(), stack.clone()));
    }
    if !note.tags.is_empty() {
        let tags: Vec<String> = note
            .tags
            .iter()
            .map(|t| outl_md::frontmatter::tag_form(t))
            .collect();
        props.push(("tags".to_string(), tags.join(" ")));
    }
    ImportPage {
        name: PageName::Named(title.to_string()),
        props,
        body: PageBody::Outline(blocks),
        stem_override: Some(outl_md::slugify(title)),
        created: note.created,
        edited: note.updated,
        source_uid: None,
    }
}
