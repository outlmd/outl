//! `outl plugin resume <id>` lifts the pause this device put on a plugin, and
//! `outl plugin list` says which ones are paused.
//!
//! The real binary, with `XDG_CONFIG_HOME` pointed at a temp dir so the
//! device's record is never the developer's own.

use outl_plugins::health::{HealthStore, Outcome};
use outl_plugins::limits::TurnKind;
use std::process::{Command, Output};
use tempfile::TempDir;

const ID: &str = "run.test.shelf";

fn outl(config: &TempDir) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_outl"));
    c.env("XDG_CONFIG_HOME", config.path());
    c
}

fn run(config: &TempDir, ws: &TempDir, args: &[&str]) -> Output {
    outl(config)
        .arg("--workspace")
        .arg(ws.path())
        .args(args)
        .output()
        .expect("spawn outl")
}

fn workspace(config: &TempDir) -> TempDir {
    let ws = TempDir::new().unwrap();
    assert!(outl(config)
        .arg("init")
        .arg(ws.path())
        .status()
        .unwrap()
        .success());
    ws
}

fn pause(config: &TempDir) -> HealthStore {
    let store = HealthStore::open(Some(config.path().join("outl/plugin-health")));
    store.name_paused(ID, "Shelf");
    for _ in 0..3 {
        store.begin_turn(ID, TurnKind::Command);
        store.end_turn(
            ID,
            TurnKind::Command,
            Outcome::Stopped { mostly_net: false },
        );
    }
    assert!(store.is_paused(ID).is_some());
    store
}

#[test]
fn resume_lifts_the_pause_and_a_second_resume_says_it_was_not_paused() {
    let config = TempDir::new().unwrap();
    let ws = workspace(&config);
    pause(&config);

    let out = run(&config, &ws, &["plugin", "resume", ID]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("resumed"));

    let after = HealthStore::open(Some(config.path().join("outl/plugin-health")));
    assert!(after.is_paused(ID).is_none(), "the pause is gone from disk");

    let again = run(&config, &ws, &["plugin", "resume", ID]);
    assert!(!again.status.success());
    assert!(String::from_utf8_lossy(&again.stderr).contains("not paused"));
}

#[test]
fn list_marks_a_paused_plugin_with_what_to_do() {
    let config = TempDir::new().unwrap();
    let ws = workspace(&config);
    let src = TempDir::new().unwrap();
    std::fs::write(
        src.path().join("plugin.json"),
        format!(
            r#"{{"id":"{ID}","name":"Shelf","version":"1.0.0","api":"^1.0","main":"index.js","capabilities":["slash-command"],"permissions":[],"contributes":{{"commands":[{{"id":"go","title":"Go"}}]}}}}"#
        ),
    )
    .unwrap();
    std::fs::write(
        src.path().join("index.js"),
        "globalThis.__outl_register({ activate(ctx) { ctx.commands.register('go', () => {}); } });",
    )
    .unwrap();
    let install = run(
        &config,
        &ws,
        &["plugin", "install", src.path().to_str().unwrap(), "--yes"],
    );
    assert!(install.status.success());
    pause(&config);

    let out = run(&config, &ws, &["plugin", "list"]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("(paused)"), "{text}");
    assert!(text.contains("outl plugin resume run.test.shelf"), "{text}");
}
