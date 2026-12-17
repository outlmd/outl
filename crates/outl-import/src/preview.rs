//! Wire shapes for a GUI import flow: the dry-run preview and the final
//! outcome of a real run.
//!
//! They live here, next to [`ImportReport`], so the shape is tested
//! without a Tauri build and a client cannot invent a second reading of
//! the same counters. Keys are camelCase; the TypeScript mirror lives in
//! `outl-desktop/src/lib/import.ts`.

use crate::detect::label;
use crate::report::{ImportReport, Reconciliation};
use serde::Serialize;

/// Most warnings a preview carries as text; `warning_count` has the total.
pub const MAX_PREVIEW_WARNINGS: usize = 200;

/// Is the chosen destination safe to import into?
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DestinationStatus {
    /// No destination was given.
    NotChecked,
    /// Missing, empty, or a fresh workspace: safe.
    Empty,
    /// Holds only the leftovers of an import that never finished: safe.
    ResumesUnfinished,
    /// An outl workspace that already holds content.
    Occupied {
        /// Sentence for the user.
        message: String,
    },
    /// Not a workspace, but holds `.md` files an import would overwrite.
    Foreign {
        /// Sentence for the user.
        message: String,
    },
    /// The path could not be inspected.
    Invalid {
        /// Sentence for the user.
        message: String,
    },
}

impl DestinationStatus {
    /// Whether an import may go ahead.
    pub fn is_safe(&self) -> bool {
        matches!(self, Self::Empty | Self::ResumesUnfinished)
    }
}

/// What a dry run found, plus the destination verdict.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    /// Adapter id (`roam`, `logseq`, ...).
    pub format_id: String,
    /// Display label of the adapter.
    pub format_label: String,
    /// Non-journal pages.
    pub pages: usize,
    /// Journal pages.
    pub journals: usize,
    /// Blocks the import would emit.
    pub blocks: usize,
    /// Blocks counted in the source.
    pub source_blocks: usize,
    /// Whether `source_blocks` was measured (older adapters cannot).
    pub source_blocks_measured: bool,
    /// Block refs that resolve.
    pub refs_resolved: usize,
    /// Block refs that match nothing in the source.
    pub refs_unresolved: usize,
    /// Block embeds that resolve.
    pub embeds_resolved: usize,
    /// Assets pulled into the workspace.
    pub assets_copied: usize,
    /// Assets referenced but not found.
    pub assets_missing: usize,
    /// Remote assets kept as URLs.
    pub assets_remote_kept: usize,
    /// Human-readable warnings, capped at [`MAX_PREVIEW_WARNINGS`].
    pub warnings: Vec<String>,
    /// Total warnings, including those past the cap.
    pub warning_count: usize,
    /// Files the adapter skipped.
    pub skipped_count: usize,
    /// Destination verdict.
    pub destination: DestinationStatus,
}

impl ImportPreview {
    /// Build from a report; the destination starts as `NotChecked`.
    pub fn from_report(report: &ImportReport) -> Self {
        Self {
            format_id: report.source.clone(),
            format_label: label(&report.source).to_string(),
            pages: report.pages,
            journals: report.journals,
            blocks: report.blocks,
            source_blocks: report.source_blocks,
            source_blocks_measured: report.source_blocks_measured,
            refs_resolved: report.refs_resolved,
            refs_unresolved: report.refs_unresolved,
            embeds_resolved: report.embeds_resolved,
            assets_copied: report.assets_copied,
            assets_missing: report.assets_missing,
            assets_remote_kept: report.assets_remote_kept,
            warnings: warning_lines(report),
            warning_count: report.warnings.len(),
            skipped_count: report.skipped.len(),
            destination: DestinationStatus::NotChecked,
        }
    }
}

fn warning_lines(report: &ImportReport) -> Vec<String> {
    report
        .warnings
        .iter()
        .take(MAX_PREVIEW_WARNINGS)
        .map(|w| format!("{}: {}", w.page, w.detail))
        .collect()
}

/// The result of a real import.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOutcome {
    /// What was counted, as in a preview.
    pub summary: ImportPreview,
    /// The post-write reconciliation, when the pipeline measured one.
    pub reconciliation: Option<Reconciliation>,
    /// Workspace the graph landed in.
    pub destination_path: String,
}

impl ImportOutcome {
    /// Build from the report of a finished run.
    pub fn from_report(report: &ImportReport, destination_path: String) -> Self {
        Self {
            summary: ImportPreview::from_report(report),
            reconciliation: report.reconciliation.clone(),
            destination_path,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::adapter_for;
    use crate::ImportOptions;
    use serde_json::Value;
    use std::path::Path;

    fn write(root: &Path, rel: &str, body: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(p, body).expect("write");
    }

    fn preview(key: &str, src: &Path) -> Value {
        let adapter = adapter_for(key, src).expect("adapter");
        let report = crate::dry_run(adapter, src, &ImportOptions::default()).expect("dry run");
        serde_json::to_value(ImportPreview::from_report(&report)).expect("serialize")
    }

    /// Each adapter's dry run serializes with the camelCase keys the
    /// frontend reads, and the counters it shows are non-zero.
    #[test]
    fn a_preview_serializes_for_every_source_format() {
        let dir = tempfile::tempdir().expect("tempdir");

        let roam = dir.path().join("backup.json");
        std::fs::write(
            &roam,
            r#"[{"title": "A", "children": [{"string": "x", "uid": "a1", "children": []}]}]"#,
        )
        .expect("write");

        let logseq = dir.path().join("logseq");
        write(&logseq, "pages/Alpha.md", "- one\n  - two\n");
        write(&logseq, "journals/2026_05_25.md", "- today\n");

        let obsidian = dir.path().join("vault");
        write(&obsidian, ".obsidian/app.json", "{}");
        write(&obsidian, "Note.md", "# Note\n\nSome prose.\n");

        let markdown = dir.path().join("docs");
        write(&markdown, "README.md", "# Docs\n\nHello.\n");

        let cases: [(&str, &Path, &str, &str); 5] = [
            ("auto", &roam, "roam", "Roam Research"),
            ("roam", &roam, "roam", "Roam Research"),
            ("logseq", &logseq, "logseq", "Logseq"),
            ("obsidian", &obsidian, "obsidian", "Obsidian"),
            ("markdown", &markdown, "markdown", "Markdown folder"),
        ];
        for (key, src, id, lbl) in cases {
            let v = preview(key, src);
            assert_eq!(v["formatId"], id, "{key}");
            assert_eq!(v["formatLabel"], lbl, "{key}");
            assert_eq!(v["destination"]["kind"], "notChecked", "{key}");
            for k in [
                "pages",
                "journals",
                "blocks",
                "sourceBlocks",
                "sourceBlocksMeasured",
                "refsResolved",
                "assetsCopied",
                "warningCount",
                "skippedCount",
            ] {
                assert!(v.get(k).is_some(), "{key}: missing {k} in {v}");
            }
            assert!(
                v["pages"].as_u64().unwrap_or(0) + v["journals"].as_u64().unwrap_or(0) > 0,
                "{key}: {v}"
            );
        }
    }

    #[test]
    fn warnings_are_capped_but_counted() {
        let mut report = ImportReport::new("roam");
        for i in 0..(MAX_PREVIEW_WARNINGS + 5) {
            report.warnings.push(crate::report::ImportWarning {
                page: format!("p{i}"),
                detail: "lossy".into(),
            });
        }
        let p = ImportPreview::from_report(&report);
        assert_eq!(p.warnings.len(), MAX_PREVIEW_WARNINGS);
        assert_eq!(p.warning_count, MAX_PREVIEW_WARNINGS + 5);
        assert_eq!(p.warnings[0], "p0: lossy");
    }

    #[test]
    fn only_vacant_destinations_are_safe() {
        assert!(DestinationStatus::Empty.is_safe());
        assert!(DestinationStatus::ResumesUnfinished.is_safe());
        assert!(!DestinationStatus::NotChecked.is_safe());
        let occupied = DestinationStatus::Occupied {
            message: "m".into(),
        };
        assert!(!occupied.is_safe());
        let v = serde_json::to_value(&occupied).expect("serialize");
        assert_eq!(v["kind"], "occupied");
        assert_eq!(v["message"], "m");
    }
}
