//! The harness `tests/reader.rs` drives the shipped Reader bundle with: hosts
//! for a rich and a text-only client, a workspace root holding the saved
//! article, and small readers over the page tree.

use std::path::Path;

use outl_actions::page::{self, PageKind};
use outl_actions::{clock, dates, tree};
use outl_core::hlc::HlcGenerator;
use outl_core::id::{ActorId, NodeId};
use outl_core::property::PropValue;
use outl_core::workspace::Workspace;
use outl_plugins::{
    BridgeOutcome, Capability, PageViewResult, PermissionSet, PluginHost, PluginManifest,
    ReadLaterEvent, ReadLaterVerdict,
};

pub const MANIFEST: &[u8] = include_bytes!("../../../../examples/reader/plugin.json");
const BUNDLE: &str = include_str!("../../../../examples/reader/index.js");
pub const ID: &str = "app.outl.examples.reader";

pub const ASSET: &str =
    "assets/3267372d4bf2ef40480c36fd87bca48c1dab8ed9aeb0ce2d09efc1283711bbc9.md";
pub const CAPTURE: &str = "01HZZZZZZZZZZZZZZZZZZZABCD";
/// `slugify("Rust Notes")` plus the last six of `CAPTURE`, lowercase.
pub const SLUG: &str = "rust-notes-zzabcd";
pub const URL: &str = "https://example.org/posts/rust";
const BODY: &str =
    "First paragraph of the article.\n\nSecond paragraph with <script>alert(1)</script> inside.\n";

/// A workspace folder holding the saved article, as `ctx.assets.readText` sees it.
pub fn workspace_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(dir.path().join("assets")).expect("assets dir");
    std::fs::write(dir.path().join(ASSET), BODY).expect("asset");
    dir
}

pub fn rich_caps() -> Vec<Capability> {
    let mut caps = text_caps();
    caps.push(Capability::ContentTransformerRich);
    caps
}

/// The TUI's form: no rich surface.
pub fn text_caps() -> Vec<Capability> {
    vec![
        Capability::SlashCommand,
        Capability::PageView,
        Capability::CaptureReadLater,
        Capability::ContentTransformerText,
    ]
}

pub fn host_with(caps: Vec<Capability>, root: Option<&Path>, store: Option<&Path>) -> PluginHost {
    let mut host = PluginHost::new(caps.into_iter().collect());
    if let Some(root) = root {
        host.set_workspace_root(root.to_path_buf());
    }
    if let Some(dir) = store {
        host.set_storage_dir(dir.to_path_buf());
    }
    let manifest = PluginManifest::parse(MANIFEST).expect("the example manifest parses");
    let perms = PermissionSet::new(manifest.permissions.clone());
    host.load_plugin(manifest, BUNDLE, perms, serde_json::json!({}))
        .expect("the shipped bundle loads into Boa");
    host
}

pub fn rich_host(root: &Path) -> PluginHost {
    host_with(rich_caps(), Some(root), None)
}

pub fn text_host(root: &Path) -> PluginHost {
    host_with(text_caps(), Some(root), None)
}

pub fn workspace() -> (Workspace, HlcGenerator) {
    let actor = ActorId::new();
    (
        Workspace::open_in_memory(actor).expect("in-memory workspace"),
        HlcGenerator::new(actor),
    )
}

pub fn today() -> String {
    dates::journal_slug(clock::today())
}

pub fn event(capture_id: &str, title: &str) -> ReadLaterEvent {
    ReadLaterEvent {
        capture_id: capture_id.into(),
        url: URL.into(),
        title: Some(title.into()),
        byline: Some("Ada Writer".into()),
        site_name: Some("Example Review".into()),
        excerpt: Some("A short excerpt.".into()),
        asset_path: Some(ASSET.into()),
        word_count: Some(420),
        captured_at_ms: 1_700_000_000_000,
        journal: today(),
        ..ReadLaterEvent::default()
    }
}

/// Deliver a capture and insist the hook took it.
pub fn capture(host: &mut PluginHost, ws: &mut Workspace, hlc: &HlcGenerator, ev: &ReadLaterEvent) {
    let verdict = host.dispatch_read_later(ws, hlc, ev).expect("dispatch");
    assert_eq!(verdict, ReadLaterVerdict::Handled);
}

/// A workspace holding the article `SLUG`, filed by the read-later hook.
pub fn filed(host: &mut PluginHost) -> (Workspace, HlcGenerator) {
    let (mut ws, hlc) = workspace();
    capture(host, &mut ws, &hlc, &event(CAPTURE, "Rust Notes"));
    (ws, hlc)
}

pub fn prop(ws: &Workspace, slug: &str, key: &str) -> Option<String> {
    page::read_text_prop(ws, page::find_by_slug(ws, slug)?, key)
}

pub fn set(ws: &mut Workspace, hlc: &HlcGenerator, node: NodeId, key: &str, value: &str) {
    page::set_property(ws, hlc, node, key, Some(PropValue::Text(value.into()))).expect("set prop");
}

/// Every block under the page, depth first, as (id, text).
pub fn blocks(ws: &Workspace, slug: &str) -> Vec<(NodeId, String)> {
    let root = page::find_by_slug(ws, slug).expect("page exists");
    let mut out = Vec::new();
    tree::walk_subtree(ws, root, |id| {
        out.push((id, ws.block_text(id).unwrap_or_default()));
        true
    });
    out
}

pub fn texts(ws: &Workspace, slug: &str) -> Vec<String> {
    blocks(ws, slug).into_iter().map(|(_, t)| t).collect()
}

pub fn highlight_ids(ws: &Workspace, slug: &str) -> Vec<NodeId> {
    let quotes = blocks(ws, slug)
        .into_iter()
        .filter(|(_, t)| t.starts_with("> "));
    quotes.map(|(id, _)| id).collect()
}

/// A bridge message on the article `SLUG`: `args` gains `"page": SLUG`.
pub fn call(
    host: &mut PluginHost,
    ws: &mut Workspace,
    hlc: &HlcGenerator,
    command: &str,
    mut args: serde_json::Value,
) -> BridgeOutcome {
    args["page"] = SLUG.into();
    host.run_bridge_command(ws, hlc, ID, SLUG, command, &args.to_string())
        .expect("the bridge accepts a declared command")
}

pub fn highlight(host: &mut PluginHost, ws: &mut Workspace, hlc: &HlcGenerator) {
    let args = serde_json::json!({ "quote": "First paragraph", "at": "0:0-15" });
    let out = call(host, ws, hlc, "highlight", args);
    assert!(out.run.errors.is_empty(), "{:?}", out.run.errors);
}

pub fn rich_html(view: Option<PageViewResult>) -> String {
    match view {
        Some(PageViewResult::Rich { html }) => html,
        other => panic!("expected a rich view, got {other:?}"),
    }
}

pub fn text_view(view: Option<PageViewResult>) -> String {
    match view {
        Some(PageViewResult::Text { content }) => content,
        other => panic!("expected a text view, got {other:?}"),
    }
}

/// A `type:: article` page whose `asset::` is whatever the test says.
pub fn article_page(ws: &mut Workspace, hlc: &HlcGenerator, slug: &str, asset: &str) {
    let id = page::open_or_create(ws, hlc, slug, slug, PageKind::Page).expect("page");
    set(ws, hlc, id, "type", "article");
    set(ws, hlc, id, "title", "Odd Asset");
    set(ws, hlc, id, "asset", asset);
}

/// The common start: a workspace folder, a rich host, and `SLUG` filed.
pub fn filed_rich() -> (tempfile::TempDir, PluginHost, Workspace, HlcGenerator) {
    let root = workspace_root();
    let mut host = rich_host(root.path());
    let (ws, hlc) = filed(&mut host);
    (root, host, ws, hlc)
}

/// What the TUI draws for `slug`.
pub fn tui_text(root: &Path, ws: &Workspace, slug: &str) -> String {
    text_view(text_host(root).render_page_view(ws, ID, slug).unwrap())
}
