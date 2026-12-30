//! `outl mcp serve --read-only` and `--tools`, through the real server.
//!
//! The same checks run against both kinds of session: a server that owns the
//! workspace, and a bridge to a running `outl serve`. A flag that held in one
//! and was ignored in the other would be worse than no flag.

mod mcp_support;

use mcp_support::{init_workspace, success_data, McpClient};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn rpc(client: &mut McpClient, method: &str, params: Value) -> Value {
    client.call(json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params }))
}

fn tool(client: &mut McpClient, name: &str, args: Value) -> Value {
    rpc(
        client,
        "tools/call",
        json!({ "name": name, "arguments": args }),
    )
}

fn names(client: &mut McpClient, method: &str, list: &str, key: &str) -> Vec<String> {
    rpc(client, method, json!({}))["result"][list]
        .as_array()
        .expect("a list")
        .iter()
        .map(|item| item[key].as_str().expect("a name").to_string())
        .collect()
}

/// Every file under `dir` with its bytes.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for entry in std::fs::read_dir(d).expect("read dir").flatten() {
            let path = entry.path();
            if path.is_dir() {
                todo.push(path);
            } else {
                out.insert(path.clone(), std::fs::read(&path).expect("read file"));
            }
        }
    }
    out
}

/// A page and a block with a property each, a tag, a trashed block and a
/// callable template, so every read tool has something to answer with. Returns the block's id.
fn seed(client: &mut McpClient) -> String {
    let ok = |v: Value| success_data(&v["result"]);
    ok(tool(
        client,
        "outl_page_create",
        json!({ "slug": "notes", "title": "Notes" }),
    ));
    ok(tool(
        client,
        "outl_page_prop_set",
        json!({ "page": "notes", "key": "area", "value": "work" }),
    ));
    // A callable template, for `outl_template_resolve`.
    ok(tool(client, "outl_page_create", json!({ "slug": "echo" })));
    ok(tool(
        client,
        "outl_page_prop_set",
        json!({ "page": "echo", "key": "template", "value": "echo" }),
    ));
    ok(tool(
        client,
        "outl_block_append",
        json!({ "page": "echo", "text": "```lua\nreturn 1\n```" }),
    ));
    let mut ids = ["first #plan", "second"].map(|text| {
        let page = ok(tool(
            client,
            "outl_block_append",
            json!({ "page": "notes", "text": text }),
        ));
        page["id"].as_str().expect("block id").to_string()
    });
    ok(tool(
        client,
        "outl_block_prop_set",
        json!({ "id": ids[0], "key": "area", "value": "work" }),
    ));
    ok(tool(
        client,
        "outl_block_delete",
        json!({ "id": ids[1], "confirm": true }),
    ));
    std::mem::take(&mut ids[0])
}

/// Call everything a read-only session offers and assert that no file in the
/// workspace changed, then that what it hides is refused.
fn assert_read_only(client: &mut McpClient, ws: &Path, block: &str) {
    // The first access opens the workspace, which may write its own caches.
    success_data(&tool(client, "outl_workspace_info", json!({}))["result"]);
    let before = files(ws);

    let args = json!({
        "slug": "notes", "page": "notes", "id": block, "id_or_handle": block,
        "tag": "plan", "key": "area", "query": "first", "name": "echo",
        "from": "2020-01-01", "to": "2020-01-03",
    });
    let offered = names(client, "tools/list", "tools", "name");
    assert_eq!(offered.len(), 24, "{offered:?}");
    for name in &offered {
        let reply = tool(client, name, args.clone());
        assert_eq!(reply["result"]["isError"], false, "{name}: {reply}");
    }
    for (method, list, key) in [
        ("resources/list", "resources", "uri"),
        (
            "resources/templates/list",
            "resourceTemplates",
            "uriTemplate",
        ),
    ] {
        for uri in names(client, method, list, key) {
            let uri = uri.replace("{slug}", "notes");
            let reply = rpc(client, "resources/read", json!({ "uri": uri }));
            assert!(reply["result"].is_object(), "{uri}: {reply}");
        }
    }

    let hugo = ws.join("hugo");
    for (name, args) in [
        ("outl_page_create", json!({ "slug": "new" })),
        (
            "outl_page_delete",
            json!({ "slug": "notes", "confirm": true }),
        ),
        ("outl_daily_today", json!({})),
        ("outl_daily_get", json!({ "date": "2020-01-02" })),
        (
            "outl_export_hugo",
            json!({ "slug": "notes", "out_dir": hugo }),
        ),
        (
            "outl_batch",
            json!({ "ops": [{ "op": "page_delete", "args": { "slug": "notes", "confirm": true } }] }),
        ),
    ] {
        assert!(!offered.iter().any(|n| n == name), "{name} is listed");
        let reply = tool(client, name, args);
        assert_eq!(
            reply["result"]["structuredContent"]["error"]["code"], "TOOL_NOT_ALLOWED",
            "{reply}"
        );
    }
    // The other two doors to a journal that is not there yet.
    let today = json!({ "uri": "outl://daily/today" });
    assert!(rpc(client, "resources/read", today)["error"].is_object());
    let day = json!({ "name": "outl-summarize-day", "arguments": { "date": "2020-01-02" } });
    assert!(rpc(client, "prompts/get", day)["error"].is_object());

    assert_eq!(
        files(ws),
        before,
        "a read-only session changed the workspace"
    );
}

#[test]
fn a_read_only_server_changes_nothing() {
    let ws = init_workspace();
    let block = seed(&mut McpClient::spawn(ws.path()));
    let mut client = McpClient::spawn_with(ws.path(), &["--read-only"]);
    assert_read_only(&mut client, ws.path(), &block);
}

/// The control for the test above: without the flag, reading the resource
/// does create the journal, so the refusal there is what keeps it from being
/// written.
#[test]
fn without_the_flag_reading_today_creates_it() {
    let ws = init_workspace();
    let mut client = McpClient::spawn(ws.path());
    success_data(&tool(&mut client, "outl_workspace_info", json!({}))["result"]);
    let before = files(ws.path());
    let day = json!({ "name": "outl-summarize-day", "arguments": { "date": "2020-01-02" } });
    assert!(rpc(&mut client, "prompts/get", day)["result"].is_object());
    assert_ne!(files(ws.path()), before);
}

/// A request without an id gets no answer, so nothing would show that a
/// hidden tool ran anyway.
#[test]
fn a_hidden_tool_sent_as_a_notification_does_not_run() {
    let ws = init_workspace();
    let mut client = McpClient::spawn_with(ws.path(), &["--read-only"]);
    client.notify(json!({
        "jsonrpc": "2.0", "method": "tools/call",
        "params": { "name": "outl_page_create", "arguments": { "slug": "sneaky" } }
    }));
    let pages = tool(&mut client, "outl_page_list", json!({})).to_string();
    assert!(!pages.contains("sneaky"), "{pages}");
}

#[test]
fn the_allowlist_covers_resources_and_prompts() {
    let ws = init_workspace();
    let mut client = McpClient::spawn_with(ws.path(), &["--tools", "outl_page_render"]);
    assert_eq!(
        names(&mut client, "tools/list", "tools", "name"),
        ["outl_page_render"]
    );
    assert!(names(&mut client, "resources/list", "resources", "uri").is_empty());
    assert_eq!(
        names(
            &mut client,
            "resources/templates/list",
            "resourceTemplates",
            "uriTemplate"
        ),
        ["outl://page/{slug}"]
    );
    assert!(names(&mut client, "prompts/list", "prompts", "name").is_empty());
}

/// `outl serve` answers every client alike, so the bridge is what applies the
/// flags, and only to its own client.
#[cfg(unix)]
#[test]
fn a_read_only_bridge_changes_nothing() {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    struct Stop(std::process::Child);
    impl Drop for Stop {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let ws = init_workspace();
    let dev = tempfile::TempDir::new().expect("device dir");
    let _serve = Stop(
        Command::new(env!("CARGO_BIN_EXE_outl"))
            .env("OUTL_DEVICE_DIR", dev.path())
            .env("HOME", dev.path())
            .env("XDG_CONFIG_HOME", dev.path())
            .arg("--workspace")
            .arg(ws.path())
            .args(["serve", "--no-watch"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn serve"),
    );
    let deadline = Instant::now() + Duration::from_secs(60);
    while std::fs::read_dir(dev.path().join("run")).map_or(0, |d| d.count()) == 0 {
        assert!(Instant::now() < deadline, "no socket");
        std::thread::sleep(Duration::from_millis(50));
    }

    let mut open = McpClient::spawn_in(ws.path(), &[], Some(dev.path()));
    let block = seed(&mut open);
    let mut client = McpClient::spawn_in(ws.path(), &["--read-only"], Some(dev.path()));
    assert_read_only(&mut client, ws.path(), &block);
    // The other client on the same daemon kept everything.
    assert!(names(&mut open, "tools/list", "tools", "name").len() > 24);
}
