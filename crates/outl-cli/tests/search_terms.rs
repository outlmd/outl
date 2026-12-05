//! `outl search`: words match in any order, ignoring case, and a blank
//! query is an error (issue 639).

use serde_json::Value;
use std::process::Command;
use tempfile::TempDir;

fn outl() -> Command {
    Command::new(env!("CARGO_BIN_EXE_outl"))
}

fn ok(out: std::process::Output) -> Value {
    if !out.status.success() {
        panic!(
            "command failed:\nstatus: {:?}\nstdout: {}\nstderr: {}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
    }
    serde_json::from_slice(&out.stdout).expect("non-JSON stdout")
}

fn init_workspace() -> TempDir {
    let dir = TempDir::new().unwrap();
    let status = outl()
        .arg("init")
        .arg(dir.path())
        .status()
        .expect("init failed");
    assert!(status.success(), "outl init must succeed");
    dir
}

fn run(ws: &TempDir, args: &[&str]) -> std::process::Output {
    outl()
        .args(["--workspace"])
        .arg(ws.path())
        .args(args)
        .output()
        .unwrap()
}

fn fixture() -> TempDir {
    let ws = init_workspace();
    ok(run(
        &ws,
        &[
            "page",
            "create",
            "terms",
            "--title",
            "TermA TermB TermC",
            "--json",
        ],
    ));
    ok(run(
        &ws,
        &[
            "block",
            "append",
            "--page",
            "terms",
            "--text",
            "TermA TermB TermC",
            "--json",
        ],
    ));
    ws
}

fn hits(ws: &TempDir, query: &str, scope: &str) -> Vec<Value> {
    let v = ok(run(ws, &["search", query, "--in", scope, "--json"]));
    let data = v.get("data").unwrap_or(&v);
    data[scope].as_array().expect("hits array").clone()
}

#[test]
fn search_blocks_matches_words_in_any_order() {
    let ws = fixture();
    assert_eq!(hits(&ws, "termc terma", "blocks").len(), 1);
}

#[test]
fn search_pages_matches_words_in_any_order() {
    let ws = fixture();
    let found = hits(&ws, "terma termc", "pages");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["slug"], "terms");
}

#[test]
fn search_pages_is_case_insensitive() {
    let ws = fixture();
    assert_eq!(hits(&ws, "TERMB TERMA", "pages").len(), 1);
}

#[test]
fn search_rejects_a_blank_query() {
    let ws = fixture();
    let out = run(&ws, &["search", "   ", "--json"]);
    assert!(!out.status.success(), "blank query must fail");
    let env: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(env["error"]["code"], "INVALID_ARG");
    assert_eq!(env["error"]["message"], "query is empty");
}
