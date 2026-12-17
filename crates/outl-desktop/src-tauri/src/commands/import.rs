//! Guided import: preview a Roam / Logseq / Obsidian / Markdown source, then
//! write it into an empty workspace.
//!
//! Hand-written rather than in `outl_tauri_shared`'s catalog, like
//! `workspace.rs`: the run needs the workspace lifecycle (the destination may
//! be the workspace this window already holds open), and mobile has no import
//! (`outl_shortcuts::support` records it). Everything decidable without Tauri
//! (adapter choice, the destination guard, the DTOs) lives in `outl-import`;
//! what is here is lock choreography and message wording.
//!
//! There is no force flag. A destination that holds content is refused, and
//! the user picks another folder: an import over live content erases it with
//! no undo (invariant 8).

use std::path::{Path, PathBuf};

use outl_core::hlc::HlcGenerator;
use outl_core::workspace::Workspace;
use outl_import::detect::{adapter_for, DetectError};
use outl_import::guard::{
    check_foreign_destination, check_workspace, clear_marker, dot_outl, read_marker, write_marker,
    GuardPass, Refusal,
};
use outl_import::preview::{DestinationStatus, ImportOutcome, ImportPreview};
use outl_import::{ImportDest, ImportOptions, ImportReport, SourceAdapter};
use serde::Deserialize;
use tauri::State;

use crate::state::AppState;

/// Knobs the dialog exposes. Everything else keeps the CLI default.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ImportRunOptions {
    preserve_timestamps: bool,
    no_assets: bool,
    keep_source_ids: bool,
}

/// The workspace this window holds open, when the destination is it.
#[derive(Clone)]
struct Active {
    root: PathBuf,
    slot: std::sync::Arc<parking_lot::Mutex<Option<Workspace>>>,
    hlc: HlcGenerator,
}

impl Active {
    fn of(state: &AppState) -> Option<Self> {
        let root = state.storage_root.lock().clone()?;
        Some(Self {
            root,
            slot: state.workspace.clone(),
            hlc: state.hlc.clone(),
        })
    }

    fn is(&self, dst: &Path) -> bool {
        same_dir(&self.root, dst)
    }
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn detect_message(e: &DetectError) -> String {
    match e {
        DetectError::Undetected(m) => format!(
            "{m}\n\nPlain Markdown folders are never auto-detected: pick \"Markdown folder\" as the format."
        ),
        other => other.to_string(),
    }
}

fn import_options(opts: ImportRunOptions) -> ImportOptions {
    ImportOptions {
        preserve_timestamps: opts.preserve_timestamps,
        import_assets: !opts.no_assets,
        keep_source_ids: opts.keep_source_ids,
        max_bytes: outl_config::load().assets.max_bytes,
        ..ImportOptions::default()
    }
}

fn resolve_adapter(source: &Path, format: &str) -> Result<&'static dyn SourceAdapter, String> {
    if !source.exists() {
        return Err(format!("{} does not exist.", source.display()));
    }
    adapter_for(format, source).map_err(|e| detect_message(&e))
}

/// The sentence a refused destination shows.
fn refusal_message(refusal: &Refusal) -> String {
    match refusal {
        Refusal::ForeignFiles { count } => format!(
            "This folder already holds {count} markdown file(s). Pick an empty folder to import into."
        ),
        Refusal::Occupied(occ) if occ.pages > 0 => format!(
            "This folder already holds {} pages. Pick an empty folder to import into.",
            occ.pages
        ),
        Refusal::Occupied(occ) => format!(
            "This folder already holds {} markdown file(s). Pick an empty folder to import into.",
            occ.unreconciled_md
        ),
    }
}

fn status_of_refusal(refusal: &Refusal) -> DestinationStatus {
    let message = refusal_message(refusal);
    match refusal {
        Refusal::ForeignFiles { .. } => DestinationStatus::Foreign { message },
        Refusal::Occupied(_) => DestinationStatus::Occupied { message },
    }
}

fn status_of_pass(pass: Result<GuardPass, Refusal>) -> DestinationStatus {
    match pass {
        Ok(GuardPass::Vacant) => DestinationStatus::Empty,
        Ok(GuardPass::ResumesUnfinished(_)) => DestinationStatus::ResumesUnfinished,
        Err(r) => status_of_refusal(&r),
    }
}

/// Inspect `dst` without writing anything.
fn destination_status(dst: &Path, active: Option<&Active>) -> DestinationStatus {
    if !dst.exists() {
        return DestinationStatus::Empty;
    }
    if !dst.is_dir() {
        return DestinationStatus::Invalid {
            message: format!("{} is not a folder.", dst.display()),
        };
    }
    if !dot_outl(dst).exists() {
        return match check_foreign_destination(dst) {
            Ok(()) => DestinationStatus::Empty,
            Err(r) => status_of_refusal(&r),
        };
    }
    let unfinished = read_marker(&dot_outl(dst));
    if let Some(active) = active.filter(|a| a.is(dst)) {
        let guard = active.slot.lock();
        return match guard.as_ref() {
            Some(ws) => status_of_pass(check_workspace(dst, ws, unfinished)),
            None => DestinationStatus::Invalid {
                message: "The workspace is still opening. Try again in a moment.".into(),
            },
        };
    }
    match outl_ws::open_read(dst) {
        Ok(ctx) => status_of_pass(check_workspace(dst, &ctx.workspace, unfinished)),
        Err(e) => DestinationStatus::Invalid {
            message: format!("Could not open {}: {e}", dst.display()),
        },
    }
}

fn preview_blocking(
    source: &Path,
    format: &str,
    destination: Option<&Path>,
    active: Option<&Active>,
) -> Result<ImportPreview, String> {
    let adapter = resolve_adapter(source, format)?;
    let report = outl_import::dry_run(adapter, source, &import_options(Default::default()))
        .map_err(|e| format!("{e}"))?;
    let mut preview = ImportPreview::from_report(&report);
    if let Some(dst) = destination {
        preview.destination = destination_status(dst, active);
    }
    Ok(preview)
}

/// Guard, mark, import, unmark. The marker stays on failure: it is what lets
/// the retry through without anyone touching the content it left behind.
fn import_into(
    ws: &mut Workspace,
    hlc: &HlcGenerator,
    root: &Path,
    adapter: &dyn SourceAdapter,
    source: &Path,
    opts: &ImportOptions,
) -> Result<ImportReport, String> {
    let dot = dot_outl(root);
    check_workspace(root, ws, read_marker(&dot)).map_err(|r| refusal_message(&r))?;
    write_marker(&dot, adapter.id(), source);
    let paths = outl_ws::layout::Paths::at(root.to_path_buf());
    let dest = ImportDest {
        workspace: ws,
        hlc,
        root: paths.root.clone(),
        pages_dir: paths.pages.clone(),
        journals_dir: paths.journals.clone(),
        orphans: paths.orphans.clone(),
    };
    match outl_import::run_import(adapter, source, dest, opts) {
        Ok(report) => {
            clear_marker(&dot);
            Ok(report)
        }
        Err(e) => Err(format!(
            "The import stopped partway: {e}. Import again into the same folder to resume."
        )),
    }
}

fn run_blocking(
    source: &Path,
    format: &str,
    destination: &Path,
    options: ImportRunOptions,
    active: Option<&Active>,
) -> Result<ImportOutcome, String> {
    let adapter = resolve_adapter(source, format)?;
    let opts = import_options(options);
    let report = match active.filter(|a| a.is(destination)) {
        // The window already holds this workspace's locks: a second open
        // would collide with them, so write through the open one. The
        // frontend's "Open workspace" then re-picks the folder, which
        // resets every per-workspace cache.
        Some(active) => {
            let mut guard = active.slot.lock();
            let ws = guard
                .as_mut()
                .ok_or("The workspace is still opening. Try again in a moment.")?;
            import_into(ws, &active.hlc, &active.root, adapter, source, &opts)?
        }
        None => {
            if let Err(r) = check_foreign_destination(destination) {
                return Err(refusal_message(&r));
            }
            let paths = outl_ws::layout::Paths::at(destination.to_path_buf());
            outl_ws::layout::init(&paths)
                .map_err(|e| format!("Could not set up {}: {e}", destination.display()))?;
            let mut ctx = outl_ws::open(destination)
                .map_err(|e| format!("Could not open {}: {e}", destination.display()))?;
            import_into(
                &mut ctx.workspace,
                &ctx.hlc,
                destination,
                adapter,
                source,
                &opts,
            )?
            // `ctx` drops here and releases the workspace lock.
        }
    };
    Ok(ImportOutcome::from_report(
        &report,
        destination.display().to_string(),
    ))
}

/// Parse `source` and report what an import would do, without writing.
///
/// `destination_path`, when given, also gets its verdict in
/// `destination`, so the dialog can refuse before the user commits.
#[tauri::command]
pub(crate) async fn import_dry_run(
    source_path: String,
    format: String,
    destination_path: Option<String>,
    state: State<'_, AppState>,
) -> Result<ImportPreview, String> {
    let active = Active::of(state.inner());
    tauri::async_runtime::spawn_blocking(move || {
        preview_blocking(
            Path::new(&source_path),
            &format,
            destination_path.as_deref().map(Path::new),
            active.as_ref(),
        )
    })
    .await
    .map_err(|e| format!("import preview task failed: {e}"))?
}

/// Import `source_path` into `destination_path`, which must hold no content.
#[tauri::command]
pub(crate) async fn import_run(
    source_path: String,
    format: String,
    destination_path: String,
    options: Option<ImportRunOptions>,
    state: State<'_, AppState>,
) -> Result<ImportOutcome, String> {
    let active = Active::of(state.inner());
    tauri::async_runtime::spawn_blocking(move || {
        run_blocking(
            Path::new(&source_path),
            &format,
            Path::new(&destination_path),
            options.unwrap_or_default(),
            active.as_ref(),
        )
    })
    .await
    .map_err(|e| format!("import task failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, rel: &str, body: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(p, body).expect("write");
    }

    fn roam(dir: &Path) -> PathBuf {
        let src = dir.join("backup.json");
        std::fs::write(
            &src,
            r#"[{"title": "A", "children": [{"string": "x", "uid": "a1", "children": []}]}]"#,
        )
        .expect("write");
        src
    }

    #[test]
    fn auto_detects_roam_and_needs_an_explicit_markdown_folder() {
        let dir = tempfile::tempdir().expect("tempdir");
        let src = roam(dir.path());
        let p = preview_blocking(&src, "auto", None, None).expect("roam");
        assert_eq!(p.format_id, "roam");
        assert_eq!(p.destination, DestinationStatus::NotChecked);

        let docs = dir.path().join("docs");
        write(&docs, "README.md", "# Docs\n\nHello.\n");
        let err = preview_blocking(&docs, "auto", None, None).expect_err("not detected");
        assert!(err.contains("\"Markdown folder\""), "{err}");
        let p = preview_blocking(&docs, "markdown", None, None).expect("explicit");
        assert_eq!(p.format_id, "markdown");
    }

    #[test]
    fn a_missing_source_is_a_plain_sentence() {
        let dir = tempfile::tempdir().expect("tempdir");
        let err = preview_blocking(&dir.path().join("nope"), "auto", None, None).expect_err("gone");
        assert!(err.contains("does not exist"), "{err}");
    }

    #[test]
    fn a_destination_with_markdown_files_is_refused_in_the_preview_and_the_run() {
        let dir = tempfile::tempdir().expect("tempdir");
        let src = roam(dir.path());
        let dst = dir.path().join("dst");
        write(&dst, "pages/mine.md", "- keep me\n");

        let p = preview_blocking(&src, "roam", Some(&dst), None).expect("preview");
        assert!(matches!(p.destination, DestinationStatus::Foreign { .. }));

        let err = run_blocking(&src, "roam", &dst, Default::default(), None).expect_err("refuse");
        assert!(err.contains("Pick an empty folder"), "{err}");
        assert_eq!(
            std::fs::read_to_string(dst.join("pages/mine.md")).expect("read"),
            "- keep me\n"
        );
    }

    #[test]
    fn a_workspace_holding_only_ops_is_refused() {
        let dir = tempfile::tempdir().expect("tempdir");
        let src = roam(dir.path());
        let dst = dir.path().join("dst");
        run_blocking(&src, "roam", &dst, Default::default(), None).expect("first import");
        let _ = std::fs::remove_dir_all(dst.join("pages"));
        let _ = std::fs::remove_dir_all(dst.join("journals"));

        let p = preview_blocking(&src, "roam", Some(&dst), None).expect("preview");
        assert!(
            matches!(p.destination, DestinationStatus::Occupied { .. }),
            "{p:?}"
        );
        let err = run_blocking(&src, "roam", &dst, Default::default(), None).expect_err("refuse");
        assert!(err.contains("already holds"), "{err}");
    }

    #[test]
    fn an_import_into_an_empty_folder_makes_a_workspace_that_reopens() {
        let dir = tempfile::tempdir().expect("tempdir");
        let src = roam(dir.path());
        let dst = dir.path().join("fresh");
        let p = preview_blocking(&src, "roam", Some(&dst), None).expect("preview");
        assert_eq!(p.destination, DestinationStatus::Empty);

        let out = run_blocking(&src, "roam", &dst, Default::default(), None).expect("import");
        assert_eq!(out.summary.format_id, "roam");
        assert!(out.summary.pages > 0);
        assert!(!dot_outl(&dst).join("import-in-progress.json").exists());

        let ctx = outl_ws::open_read(&dst).expect("reopens");
        assert!(ctx.workspace.tree().node_count() > 1);
    }
}
