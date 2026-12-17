//! CLI wording around the shared re-import guard.
//!
//! The decision (is this destination safe, did an import die halfway)
//! lives in [`outl_import::guard`] and returns data. This module turns a
//! refusal into the `--force` / `--dry-run` text, and keeps `--force`
//! itself: a forced run skips both checks, `--dry-run` never reaches them.

use anyhow::Result;
use outl_core::workspace::Workspace;
use outl_import::guard::{check_foreign_destination, check_workspace, GuardPass, Refusal};
use std::path::Path;

pub(super) use outl_import::guard::{
    clear_marker, read_marker, recovery_hint, write_marker, UnfinishedImport,
};

/// Pre-open guard for a destination that is not (yet) an outl workspace.
pub(super) fn guard_foreign_destination(dst: &Path, force: bool) -> Result<()> {
    if force {
        return Ok(());
    }
    match check_foreign_destination(dst) {
        Ok(()) => Ok(()),
        Err(refusal) => anyhow::bail!("{}", refusal_text(dst, &refusal)),
    }
}

/// Refuse to import into a workspace that already holds content, unless
/// forced. An unfinished import resumes without `--force`.
pub(super) fn guard_workspace(
    dst: &Path,
    ws: &Workspace,
    force: bool,
    unfinished: Option<UnfinishedImport>,
) -> Result<()> {
    if force {
        return Ok(());
    }
    match check_workspace(dst, ws, unfinished) {
        Ok(GuardPass::Vacant) => Ok(()),
        Ok(GuardPass::ResumesUnfinished(prev)) => {
            eprintln!(
                "note: {} holds the leftovers of a {} import from {} started {} that never finished.\n\
                 Importing again over it (no `--force` needed - nothing here is yours to lose).",
                dst.display(),
                prev.adapter,
                prev.source,
                prev.started
            );
            Ok(())
        }
        Err(refusal) => anyhow::bail!("{}", refusal_text(dst, &refusal)),
    }
}

fn refusal_text(dst: &Path, refusal: &Refusal) -> String {
    match refusal {
        Refusal::ForeignFiles { count } => format!(
            "{} is not an outl workspace but already holds {count} markdown file(s) under \
             `pages/` / `journals/`.\n\
             An import overwrites every file it emits, with no undo.\n\
             Import into a fresh directory instead, or re-run with `--force` if overwriting is \
             exactly what you want. `--dry-run` is always safe.",
            dst.display()
        ),
        Refusal::Occupied(occ) => {
            let what = match (&occ.first_with_content, occ.unreconciled_md) {
                (Some(slug), 0) => format!(
                    "{} page(s), starting with `{slug}` which holds content",
                    occ.pages
                ),
                (Some(slug), n) => format!(
                    "{} page(s), starting with `{slug}` which holds content, plus {n} markdown \
                     file(s) that were never reconciled",
                    occ.pages
                ),
                (None, n) => format!("{n} markdown file(s) that were never reconciled"),
            };
            format!(
                "{} already holds {what}.\n\
                 Importing again overwrites the pages it emits and reconciles the result through the \
                 op log - anything you wrote in outl, or received from a paired device, would be \
                 merged into the imported tree with no undo.\n\
                 This count comes from the op log, not from the `.md` files on disk: a device that \
                 synced but hasn't opened its pages yet holds the whole graph with nothing projected.\n\
                 Import into a fresh directory instead, or re-run with `--force` if overwriting is \
                 exactly what you want. `--dry-run` is always safe.",
                dst.display()
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::import::{run, ImportFlags};
    use outl_import::guard::{marker_path, occupancy, unreconciled_md};
    use std::path::PathBuf;

    /// Build a destination holding `rel` page files.
    fn dst_with(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        for rel in files {
            let p = dir.path().join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
            std::fs::write(&p, "- hi\n").expect("write");
        }
        dir
    }

    /// A workspace at `<tmp>/notes`, exactly as `outl init` leaves it.
    fn init_workspace() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().join("notes");
        crate::cmd::init::run(&root, "global", false).expect("init");
        (dir, root)
    }

    /// A roam backup holding one page with one block.
    fn roam_fixture() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("tempdir");
        let src = dir.path().join("backup.json");
        std::fs::write(
            &src,
            r#"[{"title": "A", "children": [{"string": "x", "uid": "a1", "children": []}]}]"#,
        )
        .expect("write fixture");
        (dir, src)
    }

    #[test]
    fn guard_allows_a_missing_or_empty_destination() {
        let empty = dst_with(&["pages/.keep"]);
        assert!(guard_foreign_destination(&empty.path().join("nope"), false).is_ok());
        assert!(guard_foreign_destination(empty.path(), false).is_ok());
    }

    /// A directory that isn't an outl workspace has no op log to consult,
    /// so the `.md` files on disk are the only evidence — and an import
    /// would overwrite every one of them.
    #[test]
    fn guard_refuses_a_non_workspace_directory_holding_markdown() {
        let dst = dst_with(&[
            "pages/notes.md",
            "pages/work/deep.md",
            "journals/2026-05-25.md",
        ]);
        let err = guard_foreign_destination(dst.path(), false).expect_err("must refuse");
        let msg = err.to_string();
        assert!(msg.contains("3 markdown file(s)"), "counts files: {msg}");
        assert!(msg.contains("--force"), "names the escape hatch: {msg}");
        assert!(guard_foreign_destination(dst.path(), true).is_ok());
    }

    /// The documented migration flow is `outl init ./notes && outl import
    /// roam backup.json ./notes`. `init` seeds a journal template page
    /// and today's (empty) journal, so a guard that counts pages or `.md`
    /// files refuses here — every time — and teaches the user that
    /// `--force`, the flag that destroys, is routine.
    #[test]
    fn guard_allows_a_freshly_initialized_workspace() {
        let (_tmp, root) = init_workspace();
        let ctx = crate::ws::open(&root).expect("open");
        let occ = occupancy(&ctx.workspace, &root);
        assert!(
            occ.is_vacant(),
            "`outl init` output is not user content: {occ:?}"
        );
        assert!(guard_workspace(&root, &ctx.workspace, false, None).is_ok());
    }

    /// The one that costs the graph: a laptop paired over iroh has every
    /// op but projects a page's `.md` only when that page is opened. A
    /// file-counting guard sees an empty directory and waves the import
    /// through, which fuses 66k imported blocks under page roots that
    /// already hold the synced content — in the op log, on every peer,
    /// with no undo.
    #[test]
    fn guard_refuses_a_workspace_that_exists_only_in_the_op_log() {
        let (_tmp, root) = init_workspace();
        {
            let mut ctx = crate::ws::open(&root).expect("open");
            let page = outl_actions::open_or_create_by_name(
                &mut ctx.workspace,
                &ctx.hlc,
                "meeting-notes",
                outl_actions::PageKind::Page,
            )
            .expect("create page");
            outl_actions::append_block(
                &mut ctx.workspace,
                &ctx.hlc,
                Some(page),
                Some("decision we cannot lose"),
            )
            .expect("append");
        }
        // Nothing was ever projected: no `.md`, no sidecar, ops only.
        std::fs::remove_dir_all(root.join("pages")).expect("drop pages/");
        std::fs::remove_dir_all(root.join("journals")).expect("drop journals/");
        assert_eq!(unreconciled_md(&root), 0, "no files left to count");

        let ctx = crate::ws::open(&root).expect("reopen");
        let err = guard_workspace(&root, &ctx.workspace, false, None)
            .expect_err("must refuse the import");
        let msg = err.to_string();
        assert!(msg.contains("meeting-notes"), "names the page: {msg}");
        assert!(msg.contains("op log"), "explains the evidence: {msg}");
        assert!(msg.contains("--force"), "names the escape hatch: {msg}");
    }

    /// Content the user typed into today's journal is still content, even
    /// though `init` created that page.
    #[test]
    fn guard_refuses_a_journal_the_user_wrote_in() {
        let (_tmp, root) = init_workspace();
        {
            let mut ctx = crate::ws::open(&root).expect("open");
            let today = outl_actions::open_today(&mut ctx.workspace, &ctx.hlc).expect("today");
            outl_actions::append_block(
                &mut ctx.workspace,
                &ctx.hlc,
                Some(today),
                Some("wrote this before importing"),
            )
            .expect("append");
        }
        let ctx = crate::ws::open(&root).expect("reopen");
        assert!(guard_workspace(&root, &ctx.workspace, false, None).is_err());
    }

    /// Markdown dropped into `pages/` by hand never went through
    /// `reconcile_md`, so it has no sidecar and the tree cannot see it —
    /// but an import would overwrite it all the same.
    #[test]
    fn guard_refuses_markdown_dropped_in_without_a_sidecar() {
        let (_tmp, root) = init_workspace();
        std::fs::write(root.join("pages").join("dropped.md"), "- by hand\n").expect("write");
        let ctx = crate::ws::open(&root).expect("open");
        let err = guard_workspace(&root, &ctx.workspace, false, None).expect_err("must refuse");
        assert!(
            err.to_string().contains("never reconciled"),
            "{}",
            err.to_string()
        );
    }

    #[test]
    fn guard_yields_to_an_explicit_force() {
        let (_tmp, root) = init_workspace();
        std::fs::write(root.join("pages").join("dropped.md"), "- by hand\n").expect("write");
        let ctx = crate::ws::open(&root).expect("open");
        assert!(guard_workspace(&root, &ctx.workspace, true, None).is_ok());
    }

    /// An import that died at page 40k of 66k leaves content behind, so
    /// the guard would demand `--force` on the retry — the destructive
    /// flag, as the only way to recover from a failure. The marker breaks
    /// that dead end: everything in the destination came from the failed
    /// run, so there is nothing of the user's to protect.
    #[test]
    fn an_unfinished_import_is_resumable_without_force() {
        let (_tmp, root) = init_workspace();
        let dot_outl = root.join(".outl");
        {
            let mut ctx = crate::ws::open(&root).expect("open");
            let page = outl_actions::open_or_create_by_name(
                &mut ctx.workspace,
                &ctx.hlc,
                "half-written",
                outl_actions::PageKind::Page,
            )
            .expect("create page");
            outl_actions::append_block(&mut ctx.workspace, &ctx.hlc, Some(page), Some("partial"))
                .expect("append");
        }
        let ctx = crate::ws::open(&root).expect("reopen");
        assert!(
            guard_workspace(&root, &ctx.workspace, false, None).is_err(),
            "without the marker this is indistinguishable from real content"
        );

        write_marker(&dot_outl, "roam", Path::new("/tmp/backup.json"));
        let unfinished = read_marker(&dot_outl).expect("marker round-trips");
        assert_eq!(unfinished.adapter, "roam");
        assert!(guard_workspace(&root, &ctx.workspace, false, Some(unfinished.clone())).is_ok());

        clear_marker(&dot_outl);
        assert!(read_marker(&dot_outl).is_none());
        assert!(guard_workspace(&root, &ctx.workspace, false, None).is_err());
    }

    /// The whole point of the marker, end to end: an import that dies
    /// partway leaves content behind, so without it the retry would have
    /// to be `--force` — the destructive flag as the only exit from a
    /// failure. A directory sitting where a page's `.md` must be written
    /// is the cheapest real mid-pipeline failure.
    #[test]
    fn a_failed_import_leaves_a_marker_and_the_retry_needs_no_force() {
        let (_tmp, root) = init_workspace();
        let (_src_dir, src) = roam_fixture();
        std::fs::create_dir_all(root.join("pages").join("a.md")).expect("block the write");

        let err = run("roam", &src, &root, ImportFlags::default()).expect_err("write must fail");
        let msg = err.to_string();
        assert!(msg.contains("half-populated"), "{msg}");
        assert!(msg.contains("import-in-progress.json"), "{msg}");
        assert!(
            marker_path(&root.join(".outl")).exists(),
            "the marker is what makes the retry possible — it must survive"
        );

        std::fs::remove_dir(root.join("pages").join("a.md")).expect("unblock");
        run("roam", &src, &root, ImportFlags::default()).expect("retry resumes without --force");
        assert!(
            !marker_path(&root.join(".outl")).exists(),
            "the completed retry clears it"
        );
    }

    /// A corrupt marker must not be a free pass — it reads as "no
    /// unfinished import" and the guard stays in its refusing mode.
    #[test]
    fn a_corrupt_marker_is_not_a_free_pass() {
        let (_tmp, root) = init_workspace();
        let dot_outl = root.join(".outl");
        std::fs::write(marker_path(&dot_outl), "{not json").expect("write");
        assert!(read_marker(&dot_outl).is_none());
    }

    /// End to end over the documented flow: `init` then `import` works
    /// with no flags, the marker is gone afterwards, and the *second*
    /// import — the destructive one — is the one that gets refused.
    #[test]
    fn init_then_import_needs_no_force_but_the_second_import_does() {
        let (_tmp, root) = init_workspace();
        let (_src_dir, src) = roam_fixture();

        run("roam", &src, &root, ImportFlags::default()).expect("init + import is the happy path");
        assert!(
            !marker_path(&root.join(".outl")).exists(),
            "a completed import clears its marker"
        );

        let err = run("roam", &src, &root, ImportFlags::default())
            .expect_err("re-importing over the result is destructive");
        assert!(err.to_string().contains("--force"), "{}", err);

        run(
            "roam",
            &src,
            &root,
            ImportFlags {
                force: true,
                ..Default::default()
            },
        )
        .expect("--force is the explicit opt-in");
    }

    /// `--dry-run` writes nothing, so it never reaches the guard.
    #[test]
    fn dry_run_never_touches_the_guard() {
        let dst = dst_with(&["pages/notes.md"]);
        let src_dir = tempfile::tempdir().expect("tempdir");
        let src = src_dir.path().join("backup.json");
        std::fs::write(
            &src,
            r#"[{"title": "A", "children": [{"string": "x", "uid": "a1", "children": []}]}]"#,
        )
        .expect("write fixture");
        let flags = ImportFlags {
            dry_run: true,
            json: true,
            ..Default::default()
        };
        run("roam", &src, dst.path(), flags).expect("dry-run stays allowed");
    }
}
