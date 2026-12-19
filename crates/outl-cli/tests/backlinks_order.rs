//! `outl backlinks page` (and the `outl_backlinks` MCP tool, which calls the
//! same handler) lists backlinks in the order every other client shows:
//! newest-referenced page first by default, the workspace's synced
//! `outl-backlinks-order` when a device chose one, `[display]
//! backlinks_order` while none has.
//!
//! The handler used to return the index walk's order, which put today's
//! journal near the bottom of a person page's 242 citing pages.

use serde_json::Value;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

struct Lab {
    ws: TempDir,
    cfg: TempDir,
}

fn lab(config_toml: &str) -> Lab {
    let ws = TempDir::new().unwrap();
    let cfg = TempDir::new().unwrap();
    std::fs::create_dir_all(cfg.path().join("outl")).unwrap();
    std::fs::write(cfg.path().join("outl").join("config.toml"), config_toml).unwrap();
    let lab = Lab { ws, cfg };
    let status = outl(&lab)
        .arg("init")
        .arg(lab.ws.path())
        .status()
        .expect("init failed");
    assert!(status.success(), "outl init must succeed");
    lab
}

/// Config and device identity both resolve under `XDG_CONFIG_HOME`, so the
/// developer's own `config.toml` cannot decide the order a test sees.
fn outl(lab: &Lab) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_outl"));
    cmd.env("XDG_CONFIG_HOME", lab.cfg.path())
        .env("OUTL_DEVICE_DIR", lab.cfg.path().join("device"));
    cmd
}

fn run(lab: &Lab, args: &[&str]) -> Output {
    outl(lab)
        .arg("--workspace")
        .arg(lab.ws.path())
        .args(args)
        .output()
        .expect("spawn outl")
}

fn ok(out: Output) -> Value {
    assert!(
        out.status.success(),
        "command failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    serde_json::from_slice(&out.stdout).expect("non-JSON stdout")
}

/// `target` cited first from `a-older`, then from `b-newer`, each in its own
/// process so the two block ULIDs carry different milliseconds. Both the
/// slug order and the creation order put `a-older` first, so a list that
/// is not sorted reads oldest-first.
fn seed(lab: &Lab) {
    for slug in ["target", "a-older", "b-newer"] {
        ok(run(lab, &["page", "create", slug, "--json"]));
    }
    for page in ["a-older", "b-newer"] {
        let args = [
            "block",
            "append",
            "--page",
            page,
            "--text",
            "cites [[target]]",
        ];
        ok(run(lab, &[&args[..], &["--json"]].concat()));
    }
}

fn citing_pages(lab: &Lab) -> Vec<String> {
    let env = ok(run(lab, &["backlinks", "page", "target", "--json"]));
    env["data"]["backlinks"]
        .as_array()
        .expect("backlinks is an array")
        .iter()
        .map(|b| {
            b["source_page"]["slug"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        })
        .collect()
}

/// Write the workspace's synced order the way a GUI client does: a
/// `SetProp` on the root carrying a one-item `List`.
fn store_order(ws: &Path, order: &str) {
    use std::io::Write;
    let ops = ws.join("ops");
    let log = std::fs::read_dir(&ops)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("ops-") && n.ends_with(".jsonl"))
        })
        .expect("the device op log");
    let stem = log.file_stem().unwrap().to_string_lossy().into_owned();
    let actor: outl_core::id::ActorId =
        serde_json::from_value(Value::String(stem.trim_start_matches("ops-").to_string()))
            .expect("actor");
    let op = outl_core::op::LogOp {
        ts: outl_core::hlc::Hlc {
            physical_ms: 4_000_000_000_000,
            logical: 0,
            actor,
        },
        actor,
        op: outl_core::op::Op::SetProp {
            node: outl_core::id::NodeId::root(),
            key: outl_md::view_state::BACKLINKS_ORDER_KEY.to_string(),
            value: Some(outl_core::property::PropValue::List(vec![
                outl_core::property::PropValue::Text(order.into()),
            ])),
            old_value: None,
        },
    };
    let mut f = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
    writeln!(f, "{}", serde_json::to_string(&op).unwrap()).unwrap();
    for ext in [".idx", ".nodes.idx"] {
        let _ = std::fs::remove_file(ops.join(format!(".{stem}{ext}")));
    }
}

#[test]
fn backlinks_list_the_newest_referenced_page_first_by_default() {
    let lab = lab("");
    seed(&lab);
    assert_eq!(citing_pages(&lab), ["b-newer", "a-older"]);
}

#[test]
fn the_config_default_flips_the_order_while_the_workspace_has_none() {
    let lab = lab("[display]\nbacklinks_order = \"oldest\"\n");
    seed(&lab);
    assert_eq!(citing_pages(&lab), ["a-older", "b-newer"]);
}

#[test]
fn the_workspace_order_wins_over_the_config_default() {
    let lab = lab("[display]\nbacklinks_order = \"oldest\"\n");
    seed(&lab);
    store_order(lab.ws.path(), "newest");
    assert_eq!(citing_pages(&lab), ["b-newer", "a-older"]);
}
