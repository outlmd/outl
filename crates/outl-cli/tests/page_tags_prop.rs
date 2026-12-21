//! A page tagged only through its `tags::` property is a tagged page
//! ([issue 649]).
//!
//! `docs/markdown-format.md` shows `tags:: #produto #2026-q2` as the
//! page-level way to tag a page, and the importers write user tags
//! there. `outl tag pages`, `outl tag list`, `outl query --tag` and
//! `outl page list --filter tag:` only read `#tag` tokens in block
//! text, so such a page was missing from all four while
//! `--prop tags=…` found it under a different spelling.
//!
//! [issue 649]: https://github.com/outlmd/outl/issues/649

mod mcp_support;

use std::path::Path;
use std::process::Command;

use mcp_support::{init_workspace, success_data, McpClient};
use serde_json::Value;

fn outl(ws: &Path, args: &[&str]) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_outl"))
        .arg("--workspace")
        .arg(ws)
        .args(args)
        .arg("--json")
        .output()
        .expect("spawn outl");
    assert!(
        out.status.success(),
        "outl {args:?} failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    let v: Value = serde_json::from_slice(&out.stdout).expect("non-JSON stdout");
    v["data"].clone()
}

/// `roadmap` is tagged only by property, `launch` only by a block,
/// `multi` by a property spelled the way the Logseq importer writes a
/// tag outside the tag alphabet, and `other` not at all.
fn fixture() -> tempfile::TempDir {
    let ws = init_workspace();
    let p = ws.path();
    for slug in ["roadmap", "launch", "multi", "other"] {
        outl(p, &["page", "create", slug]);
    }
    outl(p, &["page", "prop", "set", "roadmap", "tags=#product #q2"]);
    outl(
        p,
        &[
            "block",
            "append",
            "--page",
            "roadmap",
            "--text",
            "no tag here",
        ],
    );
    outl(
        p,
        &[
            "block",
            "append",
            "--page",
            "launch",
            "--text",
            "ship #product",
        ],
    );
    outl(
        p,
        &["page", "prop", "set", "multi", "tags=[[Multi Word]], ops"],
    );
    outl(
        p,
        &[
            "block",
            "append",
            "--page",
            "other",
            "--text",
            "#productive day",
        ],
    );
    ws
}

fn slugs(v: &Value, key: &str) -> Vec<String> {
    let mut out: Vec<String> = v[key]
        .as_array()
        .unwrap_or_else(|| panic!("`{key}` is not an array: {v}"))
        .iter()
        .map(|p| p["slug"].as_str().expect("slug").to_string())
        .collect();
    out.sort();
    out
}

#[test]
fn tag_pages_finds_a_page_tagged_by_its_property() {
    let ws = fixture();
    let got = outl(ws.path(), &["tag", "pages", "product"]);
    assert_eq!(slugs(&got, "pages"), ["launch", "roadmap"]);
    let hashed = outl(ws.path(), &["tag", "pages", "#product"]);
    assert_eq!(slugs(&hashed, "pages"), ["launch", "roadmap"]);
}

#[test]
fn tag_pages_reads_bare_words_and_multi_word_refs() {
    let ws = fixture();
    let ops = outl(ws.path(), &["tag", "pages", "ops"]);
    assert_eq!(slugs(&ops, "pages"), ["multi"]);
    let multi = outl(ws.path(), &["tag", "pages", "Multi Word"]);
    assert_eq!(slugs(&multi, "pages"), ["multi"]);
}

#[test]
fn tag_list_counts_a_property_tag_once_per_page() {
    let ws = fixture();
    let got = outl(ws.path(), &["tag", "list"]);
    let tags = got["tags"].as_array().expect("tags");
    let entry = |name: &str| {
        tags.iter()
            .find(|t| t["tag"] == name)
            .unwrap_or_else(|| panic!("`{name}` missing from {got}"))
    };
    assert_eq!(entry("product")["count"], 2);
    assert_eq!(entry("q2")["count"], 1);
    assert_eq!(entry("q2")["pages"], serde_json::json!(["roadmap"]));
}

#[test]
fn query_tag_and_its_negation_both_read_the_property() {
    let ws = fixture();
    let p = ws.path();
    let hit = outl(p, &["query", "--tag", "product"]);
    assert_eq!(slugs(&hit, "results"), ["launch", "roadmap"]);
    // The negative is the exact complement: a page tagged by property
    // must be hidden by `--not-tag`, or it leaks back into a list the
    // user asked to exclude it from.
    let miss = outl(p, &["query", "--not-tag", "product"]);
    let miss = slugs(&miss, "results");
    assert!(!miss.contains(&"roadmap".to_string()), "{miss:?}");
    assert!(miss.contains(&"other".to_string()), "{miss:?}");
    assert!(outl(p, &["query", "--tag", "q2", "--not-tag", "q2"])["count"] == 0);
}

#[test]
fn page_list_tag_filter_reads_the_property() {
    let ws = fixture();
    let got = outl(ws.path(), &["page", "list", "--filter", "tag:q2"]);
    assert_eq!(slugs(&got, "pages"), ["roadmap"]);
}

#[test]
fn mcp_tag_pages_finds_a_page_tagged_by_its_property() {
    let ws = fixture();
    let mut client = McpClient::spawn(ws.path());
    let _ = client.call(serde_json::json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "protocolVersion": "2024-11-05", "capabilities": {} }
    }));
    let got = client.call(serde_json::json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": { "name": "outl_tag_pages", "arguments": { "tag": "q2" } }
    }));
    assert_eq!(slugs(&success_data(&got["result"]), "pages"), ["roadmap"]);
}

#[test]
fn hugo_export_reads_tags_with_the_same_rule() {
    // The export used to split on whitespace alone, so the importer's
    // `[[Multi Word]]` became two tags and `ops,` kept its comma.
    let ws = fixture();
    let out = tempfile::TempDir::new().expect("out dir");
    let dir = out.path().to_str().expect("utf-8 path");
    outl(ws.path(), &["export", "hugo", "multi", "--out", dir]);
    let md = std::fs::read_to_string(out.path().join("multi.md")).expect("exported page");
    assert!(
        md.contains("tags = [\"Multi Word\", \"ops\"]"),
        "frontmatter: {md}"
    );
}

#[test]
fn a_tag_in_both_a_block_and_the_property_counts_the_page_once() {
    let ws = fixture();
    let p = ws.path();
    outl(
        p,
        &[
            "block",
            "append",
            "--page",
            "roadmap",
            "--text",
            "more #product",
        ],
    );
    let got = outl(p, &["tag", "list"]);
    let product = got["tags"]
        .as_array()
        .expect("tags")
        .iter()
        .find(|t| t["tag"] == "product")
        .expect("product listed")
        .clone();
    assert_eq!(product["count"], 2, "{product}");
}

#[test]
fn property_tags_match_exactly_like_block_tags() {
    // `--tag` is exact and case-sensitive on the block side, so the
    // property side must be too, or one page answers two ways.
    let ws = fixture();
    let p = ws.path();
    assert_eq!(outl(p, &["query", "--tag", "Product"])["count"], 0);
    assert_eq!(outl(p, &["query", "--tag", "prod"])["count"], 0);
    let hashed = outl(p, &["page", "list", "--filter", "tag:#q2"]);
    assert_eq!(slugs(&hashed, "pages"), ["roadmap"]);
}

#[test]
fn workspace_info_counts_property_tags() {
    // `q2`, `ops` and `Multi Word` exist only in `tags::` values.
    let ws = fixture();
    let info = outl(ws.path(), &["workspace", "info"]);
    let tags = info["tags"].as_u64().expect("tags count");
    assert!(tags >= 4, "product, q2, Multi Word, ops: {info}");
}
