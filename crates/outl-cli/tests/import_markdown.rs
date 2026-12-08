//! `outl import markdown <dir> <dst>` through the real binary: dry run,
//! a real import that `outl doctor` accepts, and the re-import guard.

use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

fn outl() -> Command {
    Command::new(env!("CARGO_BIN_EXE_outl"))
}

fn docs_folder() -> TempDir {
    let src = TempDir::new().expect("tempdir");
    let write = |rel: &str, text: &str| {
        let p = src.path().join(rel);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(p, text).expect("write");
    };
    write(
        "README.md",
        "# Project\n\nSee issue#12 and #123.\n\nowner:: team\n",
    );
    write("docs/README.md", "Docs overview.\n\n- one\n- two\n");
    write(
        "docs/guide.md",
        "# Guide\n\n## Steps\n\n1. first\n2. second\n",
    );
    write(".git/HEAD.md", "- never read\n");
    src
}

fn run(args: &[&str]) -> Output {
    outl().args(args).output().expect("running outl")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).to_string()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).to_string()
}

fn path(p: &Path) -> &str {
    p.to_str().expect("utf-8 path")
}

#[test]
fn dry_run_prints_the_summary_and_writes_nothing() {
    let src = docs_folder();
    let dst = TempDir::new().expect("tempdir");
    let out = run(&[
        "import",
        "markdown",
        path(src.path()),
        path(dst.path()),
        "--dry-run",
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("Import summary (markdown):"), "{text}");
    assert!(text.contains("tags kept literal:"), "{text}");
    let entries = std::fs::read_dir(dst.path()).expect("read dst").count();
    assert_eq!(entries, 0, "a dry run leaves the destination empty");
}

#[test]
fn a_real_import_passes_doctor_and_a_second_one_is_refused() {
    let src = docs_folder();
    let dst = TempDir::new().expect("tempdir");
    let ws = dst.path().join("ws");

    let init = run(&["init", path(&ws)]);
    assert!(init.status.success(), "{}", stderr(&init));
    let first = run(&["import", "markdown", path(src.path()), path(&ws)]);
    assert!(first.status.success(), "{}", stderr(&first));
    let summary = stdout(&first);
    assert!(!summary.contains("UNACCOUNTED"), "{summary}");
    assert!(!summary.contains("NEVER REACHED"), "{summary}");

    let doctor = run(&["doctor", path(&ws)]);
    let report = format!("{}{}", stdout(&doctor), stderr(&doctor));
    assert!(doctor.status.success(), "{report}");
    assert!(!report.contains("stale"), "{report}");

    let again = run(&["import", "markdown", path(src.path()), path(&ws)]);
    assert!(!again.status.success(), "re-import must be refused");
    assert!(stderr(&again).contains("--force"), "{}", stderr(&again));
}

#[test]
fn auto_does_not_claim_a_plain_folder_and_names_markdown() {
    let src = docs_folder();
    let dst = TempDir::new().expect("tempdir");
    let out = run(&[
        "import",
        "auto",
        path(src.path()),
        path(dst.path()),
        "--dry-run",
    ]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("markdown"), "{}", stderr(&out));
}

#[test]
fn an_unknown_source_lists_markdown() {
    let src = docs_folder();
    let dst = TempDir::new().expect("tempdir");
    let out = run(&["import", "nope", path(src.path()), path(dst.path())]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("markdown"), "{}", stderr(&out));
}
