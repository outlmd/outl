//! Re-import safety: is this destination safe to write a graph into?
//!
//! Two questions, answered separately because the evidence differs.
//!
//! 1. **Is there content here already?** Measured against the op log's
//!    materialized tree, never against the `.md` files. A workspace
//!    paired over iroh holds every op but projects a page's file only
//!    when that page is opened, so counting files sees an empty folder
//!    on a device that holds the whole graph.
//! 2. **Is that content the user's, or the wreckage of an import that
//!    died halfway?** The second is recorded by [`IMPORT_MARKER`] and
//!    must not demand an override, or the only way to recover from a
//!    failed import is the one that destroys.
//!
//! This module returns data and never prints: the CLI words a refusal
//! around `--force`, the desktop around "pick an empty folder".

use outl_core::id::NodeId;
use outl_core::workspace::Workspace;
use std::path::{Path, PathBuf};

/// Marker `outl import` drops in `.outl/` for the duration of a real
/// import.
///
/// The pipeline writes page by page, so a failure at page 40k of 66k
/// leaves a half-populated destination and no way back in: the guard
/// below (correctly) sees content, and the only override is `--force`,
/// the flag that destroys. The marker records that **everything** in
/// the destination came from an import that never finished, which makes
/// a plain re-run safe and lets the guard step aside - no override, no
/// dead end.
pub const IMPORT_MARKER: &str = "import-in-progress.json";

/// A previous import that never finished, read back from the marker.
#[derive(Debug, Clone)]
pub struct UnfinishedImport {
    /// Adapter id the dead import used.
    pub adapter: String,
    /// Source path it was reading.
    pub source: String,
    /// RFC 3339 start time.
    pub started: String,
}

/// Path of the in-progress marker inside a workspace's `.outl/`.
pub fn marker_path(dot_outl: &Path) -> PathBuf {
    dot_outl.join(IMPORT_MARKER)
}

/// Read the marker, if a previous import left one behind. Any unreadable
/// or malformed marker reads as "no unfinished import" - the guard then
/// stays in its safe (refusing) mode rather than waving a run through on
/// a corrupt file.
pub fn read_marker(dot_outl: &Path) -> Option<UnfinishedImport> {
    let raw = std::fs::read_to_string(marker_path(dot_outl)).ok()?;
    let v: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let field = |k: &str| {
        v.get(k)
            .and_then(serde_json::Value::as_str)
            .unwrap_or("unknown")
            .to_string()
    };
    Some(UnfinishedImport {
        adapter: field("adapter"),
        source: field("source"),
        started: field("started"),
    })
}

/// Drop the marker before the first page is written. Best-effort: a
/// workspace we can't write a marker into is one the import is about to
/// fail on anyway, and losing the marker only costs the user a `--force`
/// on the retry - never data.
pub fn write_marker(dot_outl: &Path, adapter: &str, src: &Path) {
    let body = serde_json::json!({
        "adapter": adapter,
        "source": src.display().to_string(),
        "started": chrono::Local::now().to_rfc3339(),
    });
    if let Err(e) = std::fs::write(marker_path(dot_outl), body.to_string()) {
        tracing::warn!("could not write the import marker: {e}");
    }
}

/// Clear the marker once the import completed. From here on the
/// destination holds finished content and the guard protects it again.
pub fn clear_marker(dot_outl: &Path) {
    if let Err(e) = std::fs::remove_file(marker_path(dot_outl)) {
        if e.kind() != std::io::ErrorKind::NotFound {
            tracing::warn!("could not clear the import marker: {e}");
        }
    }
}

/// What the destination already holds.
///
/// Measured against the **op log's materialized tree**, not the `.md`
/// files. A workspace paired over iroh receives every op through sync
/// but only projects a page's `.md` when that page is opened, so a fresh
/// laptop can hold a complete 66k-block graph with zero files on disk. A
/// file-counting guard sees `0` there and waves the import through,
/// and because `reconcile_md` derives the page root from the slug
/// (`NodeId::from_slug`, the *same* deterministic id as the page already
/// in the tree) with no sidecar to match against, the imported blocks
/// land as children **under the already-populated root**. That fusion is
/// in the op log, replicated to every peer, with no undo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Occupancy {
    /// Pages in the tree that aren't templates.
    pub pages: usize,
    /// Slug of the first page found carrying real text. `Some` is the
    /// signal that the destination holds content.
    pub first_with_content: Option<String>,
    /// `.md` files under `pages/` + `journals/` with no sidecar next to
    /// them - dropped in by hand, never reconciled, and therefore
    /// invisible to the tree. An import would overwrite them.
    pub unreconciled_md: usize,
}

impl Occupancy {
    /// Whether the destination is untouched as far as this guard cares.
    pub fn is_vacant(&self) -> bool {
        self.first_with_content.is_none() && self.unreconciled_md == 0
    }
}

/// Inspect the destination workspace.
///
/// A page counts as content when it holds at least one block with
/// non-blank text. That is deliberately **not** "the workspace has
/// pages": `outl init` seeds a `templates/journal` template page and
/// today's journal (one empty bullet, instantiated from that template),
/// so the documented `outl init ./notes && outl import roam … ./notes`
/// flow would otherwise trip the guard every single time and teach the
/// user that `--force` is routine. `--force` is the flag that destroys;
/// it must stay rare enough to make someone stop and read.
///
/// Template pages are skipped outright - they're scaffolding, and an
/// import only touches one if the source happens to carry that slug.
///
/// The text scan short-circuits on the first block it finds, so a
/// freshly-initialized workspace costs two `block_text` reads and a
/// populated one stops immediately. Nothing here forces the O(all
/// blocks) materialization pass that boot defers.
pub fn occupancy(ws: &Workspace, root: &Path) -> Occupancy {
    let page_roots: Vec<NodeId> = ws
        .tree()
        .iter_nodes()
        .filter(|(_, parent, _)| *parent == NodeId::root())
        .map(|(id, _, _)| id)
        .filter(|id| outl_actions::page_meta(ws, *id).is_some())
        .filter(|id| {
            ws.tree()
                .property(*id, outl_actions::TEMPLATE_KEY)
                .is_none()
        })
        .collect();

    let mut first_with_content = None;
    for page in &page_roots {
        if first_with_content.is_some() {
            break;
        }
        outl_actions::walk_subtree(ws, *page, |block| {
            let has_text = ws.block_text(block).is_some_and(|t| !t.trim().is_empty());
            if has_text {
                first_with_content = outl_actions::page_meta(ws, *page).map(|m| m.slug);
                return false;
            }
            true
        });
    }

    Occupancy {
        pages: page_roots.len(),
        first_with_content,
        unreconciled_md: unreconciled_md(root),
    }
}

/// Count `.md` files under `pages/` + `journals/` (recursively - page
/// slugs nest) that have no sidecar beside them.
///
/// Every file outl itself writes is projected together with its sidecar,
/// so a lone `.md` was put there by hand and has never been through
/// `reconcile_md`. It holds content the tree cannot see, and the import
/// would overwrite it.
pub fn unreconciled_md(root: &Path) -> usize {
    ["pages", "journals"]
        .iter()
        .map(|sub| {
            walkdir::WalkDir::new(root.join(sub))
                .into_iter()
                .filter_map(std::result::Result::ok)
                .filter(|e| {
                    e.file_type().is_file()
                        && e.path().extension().and_then(|x| x.to_str()) == Some("md")
                        && !outl_md::sidecar::sidecar_path_for(e.path()).exists()
                })
                .count()
        })
        .sum()
}

/// Why a destination must not be written to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Not an outl workspace, but it already holds `.md` files an import
    /// would overwrite.
    ForeignFiles {
        /// Number of lone `.md` files under `pages/` + `journals/`.
        count: usize,
    },
    /// An outl workspace that already holds content.
    Occupied(Occupancy),
}

/// A destination that passed [`check_workspace`].
#[derive(Debug)]
pub enum GuardPass {
    /// Nothing of the user's is here.
    Vacant,
    /// Everything here came from an import that never finished.
    ResumesUnfinished(UnfinishedImport),
}

/// Pre-open guard: the destination exists but is **not** an outl
/// workspace, so the only evidence available is what's on disk.
///
/// Once `.outl/` exists the op log is the authority and
/// [`check_workspace`] takes over: counting `.md` files there would both
/// miss a synced-but-unprojected graph and false-positive on the two
/// files `outl init` projects.
pub fn check_foreign_destination(dst: &Path) -> Result<(), Refusal> {
    if !dst.exists() || dot_outl(dst).exists() {
        return Ok(());
    }
    match unreconciled_md(dst) {
        0 => Ok(()),
        count => Err(Refusal::ForeignFiles { count }),
    }
}

/// Refuse a workspace that already holds content.
///
/// An import overwrites every `.md` it emits and then reconciles them,
/// so a second run against a live workspace erases whatever the user
/// wrote since the first one and fuses the imported blocks under page
/// roots that already hold synced content. There is no undo at the
/// op-log level.
///
/// An `unfinished` import (see [`IMPORT_MARKER`]) passes: everything in
/// the destination came from a run that never completed, so there is
/// nothing of the user's to protect.
pub fn check_workspace(
    dst: &Path,
    ws: &Workspace,
    unfinished: Option<UnfinishedImport>,
) -> Result<GuardPass, Refusal> {
    if let Some(prev) = unfinished {
        return Ok(GuardPass::ResumesUnfinished(prev));
    }
    let occ = occupancy(ws, dst);
    if occ.is_vacant() {
        Ok(GuardPass::Vacant)
    } else {
        Err(Refusal::Occupied(occ))
    }
}

/// `.outl/` of a workspace root.
pub fn dot_outl(root: &Path) -> PathBuf {
    root.join(".outl")
}

/// What to tell the user when the pipeline dies mid-import.
pub fn recovery_hint(dst: &Path, dot_outl: &Path) -> String {
    format!(
        "the import stopped partway and {} is left half-populated.\n\
         `{}` records that, so re-running the exact same command imports again without \
         `--force` - the guard recognises the marker.\n\
         To start clean instead, delete {} and import into a fresh directory.",
        dst.display(),
        marker_path(dot_outl).display(),
        dst.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use outl_ws::layout::{init, Paths};

    fn init_workspace() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().join("notes");
        init(&Paths::at(root.clone())).expect("init");
        (dir, root)
    }

    fn add_page(root: &Path, name: &str, text: &str) {
        let mut ctx = outl_ws::open(root).expect("open");
        let page = outl_actions::open_or_create_by_name(
            &mut ctx.workspace,
            &ctx.hlc,
            name,
            outl_actions::PageKind::Page,
        )
        .expect("create page");
        outl_actions::append_block(&mut ctx.workspace, &ctx.hlc, Some(page), Some(text))
            .expect("append");
    }

    #[test]
    fn a_missing_or_empty_destination_passes_the_foreign_check() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(check_foreign_destination(&dir.path().join("nope")).is_ok());
        assert!(check_foreign_destination(dir.path()).is_ok());
    }

    #[test]
    fn markdown_in_a_non_workspace_directory_is_refused() {
        let dir = tempfile::tempdir().expect("tempdir");
        for rel in ["pages/a.md", "pages/work/deep.md", "journals/2026-05-25.md"] {
            let p = dir.path().join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
            std::fs::write(p, "- hi\n").expect("write");
        }
        assert_eq!(
            check_foreign_destination(dir.path()),
            Err(Refusal::ForeignFiles { count: 3 })
        );
    }

    #[test]
    fn a_freshly_initialized_workspace_is_vacant() {
        let (_tmp, root) = init_workspace();
        let ctx = outl_ws::open(&root).expect("open");
        assert!(matches!(
            check_workspace(&root, &ctx.workspace, None),
            Ok(GuardPass::Vacant)
        ));
    }

    /// A device paired over iroh holds every op but no `.md`: the verdict
    /// must come from the op log, not from the files on disk.
    #[test]
    fn a_workspace_holding_only_ops_is_occupied() {
        let (_tmp, root) = init_workspace();
        add_page(&root, "meeting-notes", "decision we cannot lose");
        let _ = std::fs::remove_dir_all(root.join("pages"));
        let _ = std::fs::remove_dir_all(root.join("journals"));
        assert_eq!(unreconciled_md(&root), 0, "no files left to count");

        let ctx = outl_ws::open(&root).expect("reopen");
        match check_workspace(&root, &ctx.workspace, None) {
            Err(Refusal::Occupied(occ)) => {
                assert_eq!(occ.first_with_content.as_deref(), Some("meeting-notes"));
            }
            other => panic!("expected an occupied refusal, got {other:?}"),
        }
    }

    #[test]
    fn markdown_dropped_in_without_a_sidecar_is_occupied() {
        let (_tmp, root) = init_workspace();
        std::fs::write(root.join("pages").join("dropped.md"), "- by hand\n").expect("write");
        let ctx = outl_ws::open(&root).expect("open");
        match check_workspace(&root, &ctx.workspace, None) {
            Err(Refusal::Occupied(occ)) => assert_eq!(occ.unreconciled_md, 1),
            other => panic!("expected an occupied refusal, got {other:?}"),
        }
    }

    #[test]
    fn an_unfinished_import_resumes_and_clearing_the_marker_protects_again() {
        let (_tmp, root) = init_workspace();
        add_page(&root, "half-written", "partial");
        let dot = dot_outl(&root);
        let ctx = outl_ws::open(&root).expect("reopen");
        assert!(check_workspace(&root, &ctx.workspace, None).is_err());

        write_marker(&dot, "roam", Path::new("/tmp/backup.json"));
        let unfinished = read_marker(&dot).expect("marker round-trips");
        assert_eq!(unfinished.adapter, "roam");
        assert!(matches!(
            check_workspace(&root, &ctx.workspace, Some(unfinished)),
            Ok(GuardPass::ResumesUnfinished(_))
        ));

        clear_marker(&dot);
        assert!(read_marker(&dot).is_none());
        assert!(check_workspace(&root, &ctx.workspace, None).is_err());
    }

    #[test]
    fn a_corrupt_marker_is_not_a_free_pass() {
        let (_tmp, root) = init_workspace();
        std::fs::write(marker_path(&dot_outl(&root)), "{not json").expect("write");
        assert!(read_marker(&dot_outl(&root)).is_none());
    }
}
