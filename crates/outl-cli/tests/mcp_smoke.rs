//! Smoke test for the MCP stdio surface.
//!
//! Sends `initialize`, `tools/list`, and a handful of `tools/call`
//! round trips through the real server. This is the ground truth — if
//! Claude Desktop / Cursor break, this would too.
//!
//! The client itself lives in `mcp_support/`, shared with
//! `mcp_trash.rs`.

mod mcp_support;

use mcp_support::{init_workspace, success_data, McpClient};
use serde_json::Value;

#[test]
fn initialize_then_call_workspace_info() {
    let ws = init_workspace();
    let mut client = McpClient::spawn(ws.path());

    let init = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {}
        }
    }));
    assert_eq!(init["id"], 1);
    assert_eq!(init["result"]["serverInfo"]["name"], "outl");

    let tools = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/list"
    }));
    let list = tools["result"]["tools"]
        .as_array()
        .expect("tools list is an array");
    assert!(
        list.iter().any(|t| t["name"] == "outl_workspace_info"),
        "outl_workspace_info must be registered"
    );

    let call = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": "outl_workspace_info",
            "arguments": {}
        }
    }));
    assert_eq!(call["id"], 3);
    let data = success_data(&call["result"]);
    assert!(data["root"].is_string());
}

#[test]
fn doctor_via_mcp_does_not_lie_about_lock() {
    // Regression: doctor used to call `WorkspaceLock::acquire`, which
    // would always fail inside the MCP session (the server already
    // owns the lock) and report a non-existent contention. The fix
    // skips the lock probe and emits an info-level "probe skipped"
    // finding instead.
    let ws = init_workspace();
    let mut client = McpClient::spawn(ws.path());

    let _ = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": { "protocolVersion": "2024-11-05", "capabilities": {} }
    }));

    let resp = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": { "name": "outl_workspace_doctor", "arguments": {} }
    }));
    let data = success_data(&resp["result"]);
    let findings = data["findings"].as_array().unwrap();
    let has_lock_warning = findings.iter().any(|f| {
        f["message"]
            .as_str()
            .unwrap_or("")
            .contains("another outl process is holding the workspace lock")
    });
    assert!(
        !has_lock_warning,
        "doctor must not warn about its own lock when running in MCP session"
    );
}

#[test]
fn resources_read_after_tool_call_does_not_deadlock_on_lock() {
    // Regression: resources/read used to call `ws::open` directly,
    // which re-acquires the workspace lock. After any tool call had
    // already cached the workspace through `ServerCtx`, the lock was
    // held for the session and the resource read would fail with
    // `LockError::AlreadyHeld`. The fix routes everything through
    // `ctx.with_workspace`, reusing the cached `WsCtx`.
    let ws = init_workspace();
    let mut client = McpClient::spawn(ws.path());

    let _ = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": { "protocolVersion": "2024-11-05", "capabilities": {} }
    }));

    // Warm the cached workspace via a tool call.
    let _ = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": { "name": "outl_workspace_info", "arguments": {} }
    }));

    // Now read a resource — used to deadlock against the cached lock.
    let read = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "resources/read",
        "params": { "uri": "outl://workspace/info" }
    }));
    assert!(
        read.get("error").is_none(),
        "resources/read after tool call must not fail: {read}"
    );
    assert_eq!(read["id"], 3);
    let contents = read["result"]["contents"]
        .as_array()
        .expect("resources/read returns a contents array");
    assert!(!contents.is_empty());
    assert_eq!(contents[0]["uri"], "outl://workspace/info");
}

#[test]
fn page_create_then_get_via_mcp() {
    let ws = init_workspace();
    let mut client = McpClient::spawn(ws.path());

    // The handshake is required by some hosts; harmless if skipped, but
    // we go through it so the test mirrors real usage.
    let _ = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": { "protocolVersion": "2024-11-05", "capabilities": {} }
    }));

    let create = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": "outl_page_create",
            "arguments": { "slug": "ideas", "title": "Ideas" }
        }
    }));
    let data = success_data(&create["result"]);
    assert_eq!(data["meta"]["slug"], "ideas");

    let get = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": "outl_page_get",
            "arguments": { "slug": "ideas" }
        }
    }));
    let data = success_data(&get["result"]);
    assert_eq!(data["meta"]["title"], "Ideas");
}

/// The whole point of reading a journal over MCP is being able to act on
/// what you read. That needs a block id, and a rendered `.md` has none —
/// ids live in the sidecar, never in the markdown.
///
/// This drives the real server, so it fails if `outl_daily_today` is ever
/// flattened to its `md` field again. The unit test in
/// `mcp/tools/payload.rs` pins the projection; this one pins that the
/// resulting id actually works as a write target.
#[test]
fn daily_today_over_mcp_returns_ids_a_write_tool_can_use() {
    let ws = init_workspace();
    let mut client = McpClient::spawn(ws.path());

    let _ = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": { "protocolVersion": "2024-11-05", "capabilities": {} }
    }));

    let _ = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": "outl_daily_append",
            "arguments": { "text": "TODO ship the token diet" }
        }
    }));

    let today = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": { "name": "outl_daily_today", "arguments": {} }
    }));
    let data = success_data(&today["result"]);

    assert!(
        data["date"].is_string(),
        "outl_daily_today takes no argument, so its reply is the only \
         thing naming the journal it opened: {data}"
    );
    assert!(
        data["md"]
            .as_str()
            .unwrap_or_default()
            .contains("ship the token diet"),
        "the markdown must still be there: {data}"
    );

    let block_id = data["outline"][0]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("the journal outline must carry block ids: {data}"))
        .to_string();

    // The id is only worth returning if it is a usable write target.
    let toggled = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "tools/call",
        "params": {
            "name": "outl_block_toggle_todo",
            "arguments": { "id": block_id }
        }
    }));
    assert_eq!(
        toggled["result"]["isError"], false,
        "the id read back from the journal must work as a write target: {toggled}"
    );
}

/// `outl_export_json` exists to be an interchange format, so its payload
/// has to deserialize back into the type that produced it.
///
/// Its `blocks` are `outl_md::OutlineNode`s, whose `properties` field has
/// no `#[serde(default)]`. Any projection that drops an empty
/// `properties` breaks this on every block without one — silently, since
/// the JSON still looks fine to a reader.
#[test]
fn export_json_over_mcp_round_trips_into_the_parser_ast() {
    let ws = init_workspace();
    let mut client = McpClient::spawn(ws.path());

    let _ = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": { "protocolVersion": "2024-11-05", "capabilities": {} }
    }));

    let _ = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": "outl_page_create",
            "arguments": { "slug": "export-me", "title": "Export me" }
        }
    }));
    let _ = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": "outl_block_append",
            "arguments": { "page": "export-me", "text": "a block with no properties" }
        }
    }));

    let export = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "tools/call",
        "params": {
            "name": "outl_export_json",
            "arguments": { "slug": "export-me" }
        }
    }));
    let data = success_data(&export["result"]);

    let blocks: Vec<outl_md::OutlineNode> = serde_json::from_value(data["blocks"].clone())
        .unwrap_or_else(|e| {
            panic!("export_json must deserialize back into the parser AST ({e}): {data}")
        });
    assert!(
        blocks.iter().any(|b| b.text.contains("no properties")),
        "the exported block must survive the projection: {data}"
    );
}

/// RFC 0255 Part 1: a page that stopped syncing must come back as a
/// distinct, structured refusal, not a generic `INTERNAL` failure —
/// the caller needs to be able to tell "this page stopped syncing"
/// from "that operation failed" without parsing prose.
#[test]
fn frozen_page_update_returns_structured_refusal_not_a_generic_error() {
    let ws = init_workspace();

    // Create the page through the MCP itself so its `.md` + sidecar
    // start out consistent, then drop the client (closing stdin ends
    // the `mcp serve` process and releases the workspace lock) before
    // hand-corrupting the file on disk.
    {
        let mut client = McpClient::spawn(ws.path());
        let _ = client.call(serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2024-11-05", "capabilities": {} }
        }));
        let create = client.call(serde_json::json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "outl_page_create",
                "arguments": {
                    "slug": "frozen",
                    "title": "Frozen",
                    "content": [{ "text": "first" }]
                }
            }
        }));
        assert_eq!(create["result"]["isError"], false);
    }

    // Reproduce the exact state invariant 8 guards against: the `.md`
    // holds a line the op log never recorded, and its sidecar has
    // been re-stamped to declare those bytes faithful — the same
    // construction `outl-actions`'s own
    // `if_stale_refuses_when_the_md_carries_content_the_log_lacks`
    // uses. The hash gate alone cannot tell this apart from an
    // ordinary stale projection; only `content_lines_missing_from`
    // can, which is what the guarded write now consults.
    let md_path = ws.path().join("pages").join("frozen.md");
    let mut md = std::fs::read_to_string(&md_path).expect("read frozen.md");
    md.push_str("- only ever on disk\n");
    std::fs::write(&md_path, &md).expect("write unlogged line");

    let sidecar_path = outl_md::sidecar::sidecar_path_for(&md_path);
    let mut sidecar = outl_md::sidecar::read(&sidecar_path).expect("read sidecar");
    sidecar.last_synced_hash = outl_md::sidecar::file_hash(&md);
    outl_md::sidecar::write(&sidecar_path, &sidecar).expect("restamp sidecar");

    let mut client = McpClient::spawn(ws.path());
    let _ = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": { "protocolVersion": "2024-11-05", "capabilities": {} }
    }));

    let update = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": "outl_page_update",
            "arguments": { "slug": "frozen", "title": "Frozen (renamed)" }
        }
    }));

    assert_eq!(
        update["result"]["isError"], true,
        "a frozen page's update must fail: {update}"
    );
    let structured = &update["result"]["structuredContent"];
    assert_eq!(structured["ok"], false);
    let error = &structured["error"];
    assert_eq!(
        error["code"], "PAGE_MARKDOWN_AHEAD_OF_LOG",
        "must be the distinct code, not a generic INTERNAL failure: {error}"
    );
    assert_eq!(error["data"]["lines"], 1);
    assert!(
        error["data"]["sample"]
            .as_str()
            .unwrap_or_default()
            .contains("only ever on disk"),
        "the sample must name the content at risk: {error}"
    );
    assert_eq!(
        error["data"]["recovery_command"],
        outl_actions::error::AHEAD_OF_LOG_RECOVERY_COMMAND
    );
    assert!(
        error["data"]["path"]
            .as_str()
            .unwrap_or_default()
            .ends_with("frozen.md"),
        "must name the file at risk: {error}"
    );

    // The whole point of the guard: the bytes on disk must survive
    // untouched, not get silently deleted by the refused write.
    let after = std::fs::read_to_string(&md_path).expect("re-read frozen.md");
    assert!(
        after.contains("only ever on disk"),
        "a refused write must never delete the unlogged content: {after:?}"
    );
}

#[test]
fn query_negative_filters_reach_the_handler_over_mcp() {
    // The MCP tool and the CLI subcommand share one handler, so what
    // is actually at risk here is the *wiring*: a schema key nobody
    // reads makes `not_tags` look supported and silently filter
    // nothing, which is worse than rejecting it.
    let ws = init_workspace();
    let mut client = McpClient::spawn(ws.path());

    let _ = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": { "protocolVersion": "2024-11-05", "capabilities": {} }
    }));

    let mut id = 1;
    let mut call = |client: &mut McpClient, name: &str, args: Value| {
        id += 1;
        let resp = client.call(serde_json::json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": name, "arguments": args }
        }));
        success_data(&resp["result"])
    };

    for (slug, text) in [
        ("live", "TODO ship the parser #work"),
        ("parked", "TODO revisit this #work #someday"),
    ] {
        call(
            &mut client,
            "outl_page_create",
            serde_json::json!({ "slug": slug }),
        );
        call(
            &mut client,
            "outl_block_append",
            serde_json::json!({ "page": slug, "text": text }),
        );
    }

    let data = call(
        &mut client,
        "outl_query",
        serde_json::json!({ "tag": "work", "not_tags": ["someday"] }),
    );
    let slugs: Vec<&str> = data["results"]
        .as_array()
        .expect("results is an array")
        .iter()
        .map(|r| r["slug"].as_str().unwrap())
        .collect();
    assert_eq!(slugs, vec!["live"], "not_tags must exclude #someday");

    // A bare string where an array is expected is the shape a model
    // reaches for first; accept it rather than silently filtering
    // nothing.
    let data = call(
        &mut client,
        "outl_query",
        serde_json::json!({ "tag": "work", "not_tags": "someday" }),
    );
    assert_eq!(data["count"], 1, "a bare string must work like a 1-array");

    // A malformed exclusion list must be an error, not a silent drop.
    // This surface is driven by a model, so the shape most likely to
    // arrive wrong is the one whose failure hands back exactly the
    // rows the caller asked to hide.
    for bad in [
        serde_json::json!({ "not_tags": [null, "someday"] }),
        serde_json::json!({ "not_tags": 5 }),
        serde_json::json!({ "not_props": [{ "key": "status" }] }),
        // `tag` is a scalar; an array used to drop the filter and
        // return the whole workspace as a match.
        serde_json::json!({ "tag": ["work", "ops"] }),
    ] {
        let resp = client.call(serde_json::json!({
            "jsonrpc": "2.0",
            "id": 99,
            "method": "tools/call",
            "params": { "name": "outl_query", "arguments": bad }
        }));
        assert_eq!(
            resp["result"]["isError"], true,
            "outl_query must refuse {bad}, got {resp}"
        );
    }

    // No filter at all would return every page into the model's context
    // (issue #648); `outl_page_list` is the tool for a full listing.
    let resp = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 100,
        "method": "tools/call",
        "params": { "name": "outl_query", "arguments": {} }
    }));
    let error = &resp["result"]["structuredContent"]["error"];
    let message = error["message"].as_str().unwrap();
    assert_eq!(error["code"], "INVALID_ARG", "{resp}");
    assert!(message.contains("outl_page_list"), "{resp}");
}

#[test]
fn page_prop_delete_via_mcp() {
    let ws = init_workspace();
    let mut client = McpClient::spawn(ws.path());
    let _ = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": { "protocolVersion": "2024-11-05", "capabilities": {} }
    }));
    let tools = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/list"
    }));
    let listed = tools["result"]["tools"]
        .as_array()
        .expect("tools list")
        .iter()
        .any(|t| t["name"] == "outl_page_prop_delete");
    assert!(listed, "outl_page_prop_delete must be registered");

    let _ = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": "outl_page_create",
            "arguments": { "slug": "hb", "title": "HB" }
        }
    }));
    let _ = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "tools/call",
        "params": {
            "name": "outl_page_prop_set",
            "arguments": { "page": "hb", "key": "foo", "value": "bar" }
        }
    }));
    let deleted = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 5,
        "method": "tools/call",
        "params": {
            "name": "outl_page_prop_delete",
            "arguments": { "page": "hb", "key": "foo" }
        }
    }));
    let data = success_data(&deleted["result"]);
    assert_eq!(data["key"], "foo");

    let get = client.call(serde_json::json!({
        "jsonrpc": "2.0",
        "id": 6,
        "method": "tools/call",
        "params": {
            "name": "outl_page_prop_get",
            "arguments": { "page": "hb", "key": "foo" }
        }
    }));
    assert_eq!(get["result"]["isError"], true);
    let text = get["result"]["content"][0]["text"].as_str().unwrap_or("");
    assert!(
        text.contains("PROP_NOT_FOUND"),
        "deleted key must be gone, got {text}"
    );
}
