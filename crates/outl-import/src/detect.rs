//! Source detection: which adapter reads this source.
//!
//! One owner for the CLI (`outl import`) and the desktop import flow, so
//! the two cannot disagree about what `auto` picks or what it says when
//! it cannot pick.

use crate::adapters::logseq_db::{db_graph_dir_message, is_db_graph_dir};
use crate::adapters::{
    EvernoteAdapter, LogseqAdapter, LogseqDbAdapter, MarkdownAdapter, ObsidianAdapter, RoamAdapter,
};
use crate::SourceAdapter;
use std::path::Path;

/// Every source key [`adapter_for`] accepts, `auto` included.
pub const SOURCE_KEYS: [&str; 7] = [
    "auto",
    "roam",
    "logseq",
    "logseq-db",
    "evernote",
    "obsidian",
    "markdown",
];

/// Why no adapter could be picked.
#[derive(Debug, thiserror::Error)]
pub enum DetectError {
    /// The source key is not one of [`SOURCE_KEYS`].
    #[error(
        "unknown import source: {0} \
         (expected: roam, logseq, logseq-db, evernote, obsidian, markdown, auto)"
    )]
    UnknownSource(String),
    /// A Logseq DB graph directory: it has to be exported to EDN first.
    #[error("{0}")]
    LogseqDbDirectory(String),
    /// `auto` matched nothing.
    #[error("{0}")]
    Undetected(String),
}

/// Resolve a source key (`auto` or an explicit format) to its adapter.
pub fn adapter_for(key: &str, src: &Path) -> Result<&'static dyn SourceAdapter, DetectError> {
    match key {
        "roam" => Ok(&RoamAdapter),
        "logseq" => Ok(&LogseqAdapter),
        "logseq-db" => Ok(&LogseqDbAdapter),
        "obsidian" => Ok(&ObsidianAdapter),
        "markdown" => Ok(&MarkdownAdapter),
        "evernote" => Ok(&EvernoteAdapter),
        "auto" => auto_detect(src),
        other => Err(DetectError::UnknownSource(other.to_string())),
    }
}

/// Pick the adapter from the source's on-disk shape.
///
/// Obsidian is checked before Logseq on purpose: `.obsidian/` is the
/// unambiguous marker, while Logseq's heuristic (`pages/` +
/// `journals/`) also matches an Obsidian vault that happens to use
/// those folder names, and routing such a vault through the Logseq
/// outline parser silently drops its non-outline prose.
pub fn auto_detect(src: &Path) -> Result<&'static dyn SourceAdapter, DetectError> {
    if RoamAdapter::detect(src) {
        return Ok(&RoamAdapter);
    }
    if LogseqDbAdapter::detect(src) {
        return Ok(&LogseqDbAdapter);
    }
    if ObsidianAdapter::detect(src) {
        return Ok(&ObsidianAdapter);
    }
    // A DB graph directory matches no file layout: without this it would
    // fall through to the generic message, or (via `logseq`) import nothing.
    if is_db_graph_dir(src) {
        return Err(DetectError::LogseqDbDirectory(db_graph_dir_message(src)));
    }
    if LogseqAdapter::detect(src) {
        return Ok(&LogseqAdapter);
    }
    // Last: a vault or graph that merely keeps an export around stays
    // what it is.
    if EvernoteAdapter::detect(src) {
        return Ok(&EvernoteAdapter);
    }
    Err(DetectError::Undetected(undetected_message(src)))
}

/// The last-resort message of `auto`. `markdown` is named here because it
/// is the one source `auto` can never pick: a folder of plain `.md` files
/// looks like every other folder.
pub fn undetected_message(src: &Path) -> String {
    format!(
        "could not auto-detect the source format of {}, pass it explicitly \
         (roam = JSON backup file, logseq = graph directory, logseq-db = EDN graph export, \
         evernote = .enex file or folder, obsidian = vault directory, markdown = a directory of plain .md files)",
        src.display()
    )
}

/// Human label of an adapter id, for UIs.
pub fn label(id: &str) -> &'static str {
    match id {
        "roam" => "Roam Research",
        "logseq" => "Logseq",
        "logseq-db" => "Logseq DB",
        "obsidian" => "Obsidian",
        "markdown" => "Markdown folder",
        "evernote" => "Evernote",
        _ => "Unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Regression: an Obsidian vault that also uses `pages/` +
    /// `journals/` folder names matches Logseq's heuristic too, so
    /// `.obsidian/` must win.
    #[test]
    fn auto_detect_prefers_obsidian_marker_over_logseq_heuristic() {
        let dir = tempfile::tempdir().expect("tempdir");
        for sub in [".obsidian", "pages", "journals"] {
            std::fs::create_dir_all(dir.path().join(sub)).expect("mkdir");
        }
        assert_eq!(auto_detect(dir.path()).expect("detects").id(), "obsidian");
    }

    #[test]
    fn auto_detects_a_roam_json_file_and_a_logseq_dir() {
        let dir = tempfile::tempdir().expect("tempdir");
        let roam = dir.path().join("backup.json");
        std::fs::write(&roam, r#"[{"title": "A", "children": []}]"#).expect("write");
        assert_eq!(auto_detect(&roam).expect("detects").id(), "roam");

        let logseq = dir.path().join("graph");
        for sub in ["pages", "journals"] {
            std::fs::create_dir_all(logseq.join(sub)).expect("mkdir");
        }
        assert_eq!(auto_detect(&logseq).expect("detects").id(), "logseq");
    }

    #[test]
    fn auto_detects_enex_only_when_nothing_else_matches() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("Work")).expect("mkdir");
        let file = dir.path().join("Work/Notes.ENEX");
        std::fs::write(&file, "<en-export/>").expect("write");
        assert_eq!(auto_detect(&file).expect("detects").id(), "evernote");
        assert_eq!(auto_detect(dir.path()).expect("detects").id(), "evernote");

        std::fs::create_dir_all(dir.path().join(".obsidian")).expect("mkdir");
        assert_eq!(auto_detect(dir.path()).expect("detects").id(), "obsidian");
    }

    #[test]
    fn a_logseq_db_graph_directory_is_explained() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("db.sqlite"), b"SQLite format 3\0").expect("write");
        let msg = adapter_for("auto", dir.path())
            .err()
            .expect("refused")
            .to_string();
        assert!(msg.contains("Export EDN file"), "{msg}");
        assert!(msg.contains("outl import logseq-db"), "{msg}");
        assert!(matches!(
            auto_detect(dir.path()).err(),
            Some(DetectError::LogseqDbDirectory(_))
        ));
    }

    #[test]
    fn auto_picks_logseq_db_for_a_datoms_export_only() {
        let dir = tempfile::tempdir().expect("tempdir");
        let good = dir.path().join("graph.edn");
        std::fs::write(
            &good,
            "{:logseq.db.sqlite.export/graph-format :datoms, :datoms []}",
        )
        .expect("write");
        assert_eq!(auto_detect(&good).expect("detects").id(), "logseq-db");

        let page = dir.path().join("page.edn");
        std::fs::write(&page, "{:logseq.db.sqlite.export/export-type :page}").expect("write");
        assert!(auto_detect(&page).is_err());
    }

    /// A folder of plain `.md` files is never auto-detected, so the dead
    /// end has to name the source to pass. Explicit `markdown` works.
    #[test]
    fn auto_never_picks_markdown_and_its_error_names_it() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("README.md"), "# Docs\n").expect("write");
        let err = adapter_for("auto", dir.path()).err().expect("undetected");
        assert!(matches!(err, DetectError::Undetected(_)));
        assert!(
            err.to_string()
                .contains("markdown = a directory of plain .md files"),
            "{err}"
        );
        assert_eq!(
            adapter_for("markdown", dir.path()).expect("explicit").id(),
            "markdown"
        );
    }

    #[test]
    fn an_unknown_key_lists_the_valid_ones() {
        let dir = tempfile::tempdir().expect("tempdir");
        let err = adapter_for("nope", dir.path()).err().expect("unknown");
        assert!(
            err.to_string().contains("obsidian, markdown, auto"),
            "{err}"
        );
    }

    #[test]
    fn every_source_key_but_auto_has_a_label() {
        for key in SOURCE_KEYS.iter().filter(|k| **k != "auto") {
            assert_ne!(label(key), "Unknown", "{key}");
        }
    }
}
