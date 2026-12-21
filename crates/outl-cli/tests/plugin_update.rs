//! `outl plugin update` on the paths that need no network: nothing to update
//! is an answer, and a plugin that is not installed is an error.
//!
//! The update itself is covered against a loopback registry in
//! `outl-plugins` (`registry/update_tests.rs`).

use std::process::{Command, Output};
use tempfile::TempDir;

fn update(args: &[&str]) -> Output {
    let config = TempDir::new().unwrap();
    let ws = TempDir::new().unwrap();
    let outl = || {
        let mut c = Command::new(env!("CARGO_BIN_EXE_outl"));
        c.env("XDG_CONFIG_HOME", config.path());
        c
    };
    assert!(outl()
        .arg("init")
        .arg(ws.path())
        .status()
        .unwrap()
        .success());
    outl()
        .arg("--workspace")
        .arg(ws.path())
        .args(["plugin", "update"])
        .args(args)
        .output()
        .expect("spawn outl")
}

#[test]
fn a_workspace_with_no_plugins_has_nothing_to_update() {
    let out = update(&[]);
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "No plugins installed."
    );
}

#[test]
fn updating_a_plugin_that_is_not_installed_fails_and_says_so() {
    let out = update(&["run.test.nope", "--yes"]);
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("`run.test.nope` is not installed"), "{err}");
}
