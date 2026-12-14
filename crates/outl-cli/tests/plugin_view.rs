//! `outl plugin view <plugin-id> <slug>` prints a plugin's text view of a
//! page, and refuses in one line when there is no text to print.
//!
//! The real binary, the real installer and the real Boa engine: a plugin
//! directory is installed with `outl plugin install --yes` and rendered in
//! a fresh process, which is the path a script takes.

use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

const PLUGIN_ID: &str = "run.test.shelf";

fn outl() -> Command {
    Command::new(env!("CARGO_BIN_EXE_outl"))
}

fn init_workspace() -> TempDir {
    let dir = TempDir::new().unwrap();
    let status = outl().arg("init").arg(dir.path()).status().expect("init");
    assert!(status.success());
    dir
}

fn run(ws: &TempDir, args: &[&str]) -> Output {
    outl()
        .arg("--workspace")
        .arg(ws.path())
        .args(args)
        .output()
        .expect("spawn outl")
}

fn ok(ws: &TempDir, args: &[&str]) {
    let out = run(ws, args);
    assert!(
        out.status.success(),
        "{args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn write_plugin(dir: &Path, view_body: &str) {
    std::fs::write(
        dir.join("plugin.json"),
        format!(
            r#"{{"id":"{PLUGIN_ID}","name":"Shelf","version":"1.0.0","api":"^1.0","main":"index.js",
                "capabilities":["page-view"],"permissions":["read-page"],
                "contributes":{{"pageViews":[{{"pageType":"reading-list"}}]}}}}"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("index.js"),
        format!(
            "globalThis.__outl_register({{ activate(ctx) {{ \
             ctx.views.register('reading-list', (page) => {view_body}); }} }});"
        ),
    )
    .unwrap();
}

/// A workspace holding a `reading-list` page and the plugin installed.
fn workspace_with(view_body: &str) -> TempDir {
    let ws = init_workspace();
    ok(&ws, &["page", "create", "shelf", "--json"]);
    ok(&ws, &["page", "prop", "set", "shelf", "type=reading-list"]);
    ok(&ws, &["page", "create", "plain", "--json"]);
    let src = TempDir::new().unwrap();
    write_plugin(src.path(), view_body);
    ok(
        &ws,
        &["plugin", "install", src.path().to_str().unwrap(), "--yes"],
    );
    ws
}

#[test]
fn a_text_view_is_printed_to_stdout() {
    let ws = workspace_with("({ kind: 'text', content: 'VIEW of ' + page.slug })");

    let out = run(&ws, &["plugin", "view", PLUGIN_ID, "shelf"]);

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "VIEW of shelf\n");
}

#[test]
fn a_rich_only_view_is_one_line_on_stderr_and_a_failure() {
    let ws = workspace_with("({ kind: 'rich', html: '<p>hi</p>' })");

    let out = run(&ws, &["plugin", "view", PLUGIN_ID, "shelf"]);

    assert!(!out.status.success());
    assert!(out.stdout.is_empty(), "nothing on stdout for a rich view");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("rich view"), "stderr: {err}");
    assert_eq!(err.trim().lines().count(), 1, "one line, got: {err}");
}

#[test]
fn a_page_the_plugin_does_not_render_is_a_failure_not_an_empty_view() {
    let ws = workspace_with("({ kind: 'text', content: 'never' })");

    let out = run(&ws, &["plugin", "view", PLUGIN_ID, "plain"]);

    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("no view"), "stderr: {err}");
}
