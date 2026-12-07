//! RFC 0683: the synced backlinks view is hidden state. The CLI and the MCP
//! tools neither list it, nor let a property write touch it, and `outl
//! doctor` reports nothing for the root `SetProp`s it leaves behind.

use serde_json::Value;
use std::process::{Command, Output};
use tempfile::TempDir;

use outl_md::view_state::VIEW_STATE_KEYS;

fn outl() -> Command {
    Command::new(env!("CARGO_BIN_EXE_outl"))
}

fn init_workspace() -> TempDir {
    let dir = TempDir::new().unwrap();
    let device = dir.path().join("device");
    std::fs::create_dir_all(&device).unwrap();
    let status = outl()
        .env("OUTL_DEVICE_DIR", &device)
        .arg("init")
        .arg(dir.path())
        .status()
        .expect("init failed");
    assert!(status.success(), "outl init must succeed");
    dir
}

fn run(ws: &TempDir, args: &[&str]) -> Output {
    outl()
        .env("OUTL_DEVICE_DIR", ws.path().join("device"))
        .args(["--workspace"])
        .arg(ws.path())
        .args(args)
        .output()
        .expect("spawn outl")
}

fn json(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "non-JSON stdout ({e}): {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

fn ok(out: Output) -> Value {
    let env = json(&out);
    assert!(out.status.success() && env["ok"] == true, "failed: {env}");
    env
}

/// Append a `SetProp` carrying `key` to the device's own op log, the way a
/// synced peer (or this binary's own GUI clients) would have written it.
fn plant(ws: &TempDir, node: outl_core::id::NodeId, key: &str) {
    use std::io::Write;
    let ops = ws.path().join("ops");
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
    let ts = outl_core::hlc::Hlc {
        physical_ms: 4_000_000_000_000,
        logical: 0,
        actor,
    };
    let op = outl_core::op::LogOp {
        ts,
        actor,
        op: outl_core::op::Op::SetProp {
            node,
            key: key.to_string(),
            value: Some(outl_core::property::PropValue::List(vec![
                outl_core::property::PropValue::Text("true".into()),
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
fn cli_refuses_and_hides_view_state_keys() {
    let ws = init_workspace();
    let created = ok(run(
        &ws,
        &["page", "create", "ideas", "--title", "Ideas", "--json"],
    ));
    let root_id = created["data"]["meta"]["id"]
        .as_str()
        .expect("page id")
        .to_string();
    let node: outl_core::id::NodeId =
        serde_json::from_value(Value::String(root_id.clone())).expect("page root id");

    for key in VIEW_STATE_KEYS {
        plant(&ws, node, key);
    }
    plant(&ws, outl_core::id::NodeId::root(), "outl-backlinks-order");

    // Refused as a property write, with a sentence that names the real control.
    let set = run(
        &ws,
        &[
            "block",
            "prop",
            "set",
            &root_id,
            "outl-backlinks-filter=x",
            "--json",
        ],
    );
    assert!(!set.status.success(), "a view-state write must be refused");
    let out =
        String::from_utf8_lossy(&set.stdout).to_string() + &String::from_utf8_lossy(&set.stderr);
    assert!(out.contains("Filter button"), "{out}");

    // `outl page prop set` takes the same refusal: a bare Text there would win
    // LWW over the real filter another device wrote.
    let page_set = run(
        &ws,
        &[
            "page",
            "prop",
            "set",
            "ideas",
            "outl-backlinks-filter=x",
            "--json",
        ],
    );
    assert!(
        !page_set.status.success(),
        "a view-state write through `page prop set` must be refused"
    );
    let out = String::from_utf8_lossy(&page_set.stdout).to_string()
        + &String::from_utf8_lossy(&page_set.stderr);
    assert!(out.contains("Filter button"), "{out}");
    let page_get = run(
        &ws,
        &[
            "page",
            "prop",
            "get",
            "ideas",
            "outl-backlinks-filter",
            "--json",
        ],
    );
    assert!(
        !page_get.status.success(),
        "a view-state read through `page prop get` must be refused"
    );

    // Hidden from every listing.
    let page_list = ok(run(&ws, &["page", "prop", "list", "ideas", "--json"]));
    let block_list = ok(run(&ws, &["block", "prop", "list", &root_id, "--json"]));
    for (what, list) in [
        ("page prop list", page_list),
        ("block prop list", block_list),
    ] {
        let dump = list.to_string();
        for key in VIEW_STATE_KEYS {
            assert!(!dump.contains(key), "{what} leaked {key}: {dump}");
        }
    }

    // Deleting one through the property path is refused too.
    let del = run(
        &ws,
        &[
            "block",
            "prop",
            "delete",
            &root_id,
            "outl-backlinks-filter",
            "--json",
        ],
    );
    assert!(!del.status.success(), "delete must be refused");

    // Doctor: the root SetProp is not an op for a node that never arrived.
    let doctor = run(&ws, &["doctor", "--json"]);
    let text = String::from_utf8_lossy(&doctor.stdout).to_string();
    assert!(
        !text.contains("never arrived") && !text.contains("never created"),
        "{text}"
    );
}

/// The keys are reserved on a page root and on `NodeId::root()`, where
/// `project_blocks` hides them. On an ordinary block the same spelling is a
/// property the `.md` and the outline show, so `block prop` must too.
#[test]
fn an_ordinary_block_keeps_a_view_state_spelled_property() {
    let ws = init_workspace();
    ok(run(
        &ws,
        &["page", "create", "ideas", "--title", "Ideas", "--json"],
    ));
    let block = ok(run(
        &ws,
        &[
            "block", "append", "--page", "ideas", "--text", "task", "--json",
        ],
    ));
    let id = block["data"]["id"].as_str().expect("block id").to_string();
    let node: outl_core::id::NodeId =
        serde_json::from_value(Value::String(id.clone())).expect("block node id");
    let key = VIEW_STATE_KEYS[2];
    plant(&ws, node, key);

    let listed = ok(run(&ws, &["block", "prop", "list", &id, "--json"]));
    assert!(
        listed.to_string().contains(key),
        "hidden on a block: {listed}"
    );
    let got = ok(run(&ws, &["block", "prop", "get", &id, key, "--json"]));
    assert_eq!(got["data"]["key"], key);
    ok(run(
        &ws,
        &[
            "block",
            "prop",
            "set",
            &id,
            &format!("{key}=false"),
            "--json",
        ],
    ));
    ok(run(&ws, &["block", "prop", "delete", &id, key, "--json"]));
}
