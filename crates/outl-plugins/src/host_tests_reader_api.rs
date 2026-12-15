//! What a reader-style plugin needs from the host: `ctx.assets`, properties on
//! `appendTree` nodes, the `form` hint on a page view, and a queue view that
//! lists data from other pages and from its own storage.

use super::*;
use crate::host::project;
use crate::host::tests::ws;
use crate::model::PageViewResult;
use outl_actions::block;
use outl_actions::page::{self, PageKind};
use outl_core::property::PropValue;

const ID: &str = "run.x.reader";
const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn manifest() -> PluginManifest {
    PluginManifest::parse(
        format!(
            r#"{{
            "id": "{ID}", "name": "Reader", "version": "1.0.0", "api": "^1.1", "main": "i.js",
            "capabilities": ["slash-command", "page-view"],
            "permissions": ["read-page", "write-page", "submit-op", "storage:local"],
            "contributes": {{
                "commands": [{{ "id": "go", "title": "Go" }}],
                "pageViews": [{{ "pageType": "queue" }}]
            }}
        }}"#
        )
        .as_bytes(),
    )
    .unwrap()
}

fn perms(list: &[Permission]) -> PermissionSet {
    PermissionSet::new(list.to_vec())
}

const ALL: &[Permission] = &[
    Permission::ReadPage,
    Permission::WritePage,
    Permission::SubmitOp,
    Permission::StorageLocal,
];

fn client(rich: bool) -> Vec<Capability> {
    let mut caps = vec![Capability::SlashCommand, Capability::PageView];
    if rich {
        caps.push(Capability::ContentTransformerRich);
    }
    caps
}

fn host(client: &[Capability], approved: &[Permission], js: &str) -> PluginHost {
    let mut host = PluginHost::new(client.iter().copied().collect());
    host.load_plugin(manifest(), js, perms(approved), serde_json::Value::Null)
        .unwrap();
    host
}

fn run(h: &mut PluginHost, ws: &mut Workspace, hlc: &HlcGenerator) -> Result<PluginRun> {
    h.run_command(ws, hlc, ID, "go")
}

fn queue_page(ws: &mut Workspace, hlc: &HlcGenerator) {
    let p = page::open_or_create(ws, hlc, "queue", "Queue", PageKind::Page).unwrap();
    page::set_property(ws, hlc, p, "type", Some(PropValue::Text("queue".into()))).unwrap();
}

fn text_of(v: Option<PageViewResult>) -> String {
    match v {
        Some(PageViewResult::Text { content }) => content,
        other => panic!("expected a text view, got {other:?}"),
    }
}

// --- ctx.assets ------------------------------------------------------------

fn workspace_with_article(text: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("assets")).unwrap();
    std::fs::write(dir.path().join(format!("assets/{HASH}.md")), text).unwrap();
    dir
}

const READ_JS: &str = r#"globalThis.__outl_register({ activate(ctx) {
    ctx.commands.register('go', (args) => {
        const t = ctx.assets.readText(args && args.path);
        ctx.log.info(t === null ? 'null' : 'text:' + t);
    });
} });"#;

fn read(h: &mut PluginHost, path: &str) -> Result<PluginRun> {
    let (mut ws, hlc) = ws();
    let args = serde_json::json!({ "path": path });
    h.run_command_with_args(&mut ws, &hlc, ID, "go", Some(&args))
}

#[test]
fn assets_read_text_returns_the_stored_article() {
    let root = workspace_with_article("# Artigo\n\ncorpo");
    let mut h = host(&client(false), ALL, READ_JS);
    h.set_workspace_root(root.path().to_path_buf());
    let r = read(&mut h, &format!("assets/{HASH}.md")).unwrap();
    assert_eq!(r.logs, ["text:# Artigo\n\ncorpo"]);
}

#[test]
fn assets_read_text_is_null_when_the_file_is_not_here_yet() {
    let root = tempfile::tempdir().unwrap();
    let mut h = host(&client(false), ALL, READ_JS);
    h.set_workspace_root(root.path().to_path_buf());
    let r = read(&mut h, &format!("assets/{HASH}.md")).unwrap();
    assert_eq!(r.logs, ["null"]);
}

#[test]
fn assets_read_text_throws_without_read_page_even_with_a_root() {
    let root = workspace_with_article("secret");
    let mut h = host(
        &client(false),
        &[Permission::WritePage, Permission::SubmitOp],
        READ_JS,
    );
    h.set_workspace_root(root.path().to_path_buf());
    let err = read(&mut h, &format!("assets/{HASH}.md")).unwrap_err();
    assert!(err.to_string().contains("needs the `read-page`"), "{err}");
}

#[test]
fn assets_read_text_throws_when_the_host_has_no_workspace_root() {
    let mut h = host(&client(false), ALL, READ_JS);
    let err = read(&mut h, &format!("assets/{HASH}.md")).unwrap_err();
    assert!(err.to_string().contains("needs the `read-page`"), "{err}");
}

#[test]
fn assets_read_text_refuses_any_path_that_is_not_a_read_later_article() {
    let root = workspace_with_article("x");
    std::fs::write(root.path().join("pages.md"), "private").unwrap();
    let mut h = host(&client(false), ALL, READ_JS);
    h.set_workspace_root(root.path().to_path_buf());
    for bad in [
        "pages.md",
        "assets/../pages.md",
        "../pages.md",
        "assets/a.md",
    ] {
        let err = read(&mut h, bad).unwrap_err();
        assert!(
            err.to_string().contains("ctx.assets.readText"),
            "{bad}: {err}"
        );
    }
}

#[test]
fn a_page_view_can_read_an_article_too() {
    let root = workspace_with_article("corpo");
    let js = r#"globalThis.__outl_register({ activate(ctx) {
        ctx.views.register('queue', (page) => ({
            kind: 'text',
            content: ctx.assets.readText('assets/0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef.md'),
        }));
    } });"#;
    let (mut ws, hlc) = ws();
    queue_page(&mut ws, &hlc);
    let mut h = host(&client(false), ALL, js);
    h.set_workspace_root(root.path().to_path_buf());
    assert_eq!(
        text_of(h.render_page_view(&ws, ID, "queue").unwrap()),
        "corpo"
    );
}

// --- TreeNode.props --------------------------------------------------------

const TREE_JS: &str = r#"globalThis.__outl_register({ activate(ctx) {
    ctx.commands.register('go', () => ctx.page.appendTree('saved', [
        { text: 'article', props: { url: 'https://x.test', status: 'unread' },
          children: [{ text: 'note', props: { kind: 'highlight' } }, { text: 'plain' }] },
    ]));
    ctx.commands.register('bad-deep', () => ctx.page.appendTree('fresh', [
        { text: 'ok', props: { url: 'https://x.test' },
          children: [{ text: 'deep', props: { 'page-slug': 'forged' } }] },
    ]));
    ctx.commands.register('bad-value', () => ctx.page.appendTree('fresh', [
        { text: 'ok', props: { url: 'a\nb' } },
    ]));
} });"#;

#[test]
fn append_tree_props_land_on_the_created_blocks() {
    let (mut ws, hlc) = ws();
    let mut h = host(&client(false), ALL, TREE_JS);
    let r = run(&mut h, &mut ws, &hlc).unwrap();
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let model = project::build_read_model(&ws);
    let by_text = |t: &str| model.blocks.iter().find(|b| b.text == t).unwrap();
    let article = by_text("article");
    assert_eq!(
        article.props.get("url").map(String::as_str),
        Some("https://x.test")
    );
    assert_eq!(
        article.props.get("status").map(String::as_str),
        Some("unread")
    );
    assert_eq!(
        by_text("note").props.get("kind").map(String::as_str),
        Some("highlight")
    );
    assert!(by_text("plain").props.is_empty());
}

#[test]
fn a_reserved_key_deep_in_the_tree_refuses_the_whole_intent_and_creates_nothing() {
    let (mut ws, hlc) = ws();
    let before = project::build_read_model(&ws);
    let mut h = host(&client(false), ALL, TREE_JS);
    let r = h.run_command(&mut ws, &hlc, ID, "bad-deep").unwrap();
    assert_eq!(r.applied, 0);
    assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
    assert!(r.errors[0].contains("reserved"), "{:?}", r.errors);
    let after = project::build_read_model(&ws);
    assert_eq!(
        after.pages.len(),
        before.pages.len(),
        "the target page was created"
    );
    assert!(after
        .blocks
        .iter()
        .all(|b| b.text != "ok" && b.text != "deep"));
}

#[test]
fn a_multi_line_prop_value_refuses_the_whole_intent() {
    let (mut ws, hlc) = ws();
    let mut h = host(&client(false), ALL, TREE_JS);
    let r = h.run_command(&mut ws, &hlc, ID, "bad-value").unwrap();
    assert_eq!(r.applied, 0);
    assert!(r.errors[0].contains("single line"), "{:?}", r.errors);
    assert!(project::build_read_model(&ws).blocks.is_empty());
}

#[test]
fn append_tree_props_need_write_page() {
    let (mut ws, hlc) = ws();
    let mut h = host(&client(false), &[Permission::ReadPage], TREE_JS);
    let r = run(&mut h, &mut ws, &hlc).unwrap();
    assert_eq!(r.applied, 0);
    assert!(!r.errors.is_empty());
    assert!(project::build_read_model(&ws).blocks.is_empty());
}

// --- form hint -------------------------------------------------------------

const FORM_JS: &str = r#"globalThis.__outl_register({ activate(ctx) {
    ctx.views.register('queue', (page) => ({ kind: 'text', content: String(page.form) }));
} });"#;

#[test]
fn the_view_argument_says_rich_on_a_client_with_a_rich_surface_and_text_otherwise() {
    let (mut ws, hlc) = ws();
    queue_page(&mut ws, &hlc);
    let mut gui = host(&client(true), ALL, FORM_JS);
    assert_eq!(
        text_of(gui.render_page_view(&ws, ID, "queue").unwrap()),
        "rich"
    );
    let mut tui = host(&client(false), ALL, FORM_JS);
    assert_eq!(
        text_of(tui.render_page_view(&ws, ID, "queue").unwrap()),
        "text"
    );
}

// --- what a queue view can see --------------------------------------------

const QUEUE_JS: &str = r#"globalThis.__outl_register({ activate(ctx) {
    ctx.commands.register('go', () => ctx.storage.set('seen', { ids: ['a', 'b'] }));
    ctx.views.register('queue', (page) => {
        const pages = ctx.page.list().filter((p) => p.props.type === 'article');
        const lines = pages.map((p) => p.slug + '|' + p.props.url + '|' +
            ctx.blocks.query({ page: p.slug }).map((b) => b.text).join('+'));
        const seen = ctx.storage.get('seen');
        return { kind: 'text', content: lines.join(';') + '#' + JSON.stringify(seen) +
            '#' + page.blocks.length };
    });
} });"#;

fn article(ws: &mut Workspace, hlc: &HlcGenerator, slug: &str, url: &str, body: &str) {
    let p = page::open_or_create(ws, hlc, slug, slug, PageKind::Page).unwrap();
    page::set_property(ws, hlc, p, "type", Some(PropValue::Text("article".into()))).unwrap();
    page::set_property(ws, hlc, p, "url", Some(PropValue::Text(url.into()))).unwrap();
    block::create_under(ws, hlc, p, Some(body)).unwrap();
}

#[test]
fn a_view_turn_sees_every_page_with_props_and_the_blocks_of_other_pages() {
    let (mut ws, hlc) = ws();
    queue_page(&mut ws, &hlc);
    article(&mut ws, &hlc, "one", "https://one.test", "first body");
    article(&mut ws, &hlc, "two", "https://two.test", "second body");
    let mut h = host(&client(false), ALL, QUEUE_JS);
    let out = text_of(h.render_page_view(&ws, ID, "queue").unwrap());
    let mut lines: Vec<&str> = out.split('#').next().unwrap().split(';').collect();
    lines.sort_unstable();
    assert_eq!(
        lines,
        [
            "one|https://one.test|first body",
            "two|https://two.test|second body"
        ]
    );
    // The queue page itself has no blocks: `page.blocks` is only its own.
    assert!(out.ends_with("#0"), "{out}");
}

#[test]
fn a_value_a_command_stored_is_readable_in_a_later_view_render() {
    let dir = tempfile::tempdir().unwrap();
    let (mut ws, hlc) = ws();
    queue_page(&mut ws, &hlc);
    let mut h = host(&client(false), ALL, QUEUE_JS);
    h.set_storage_dir(dir.path().to_path_buf());

    let before = text_of(h.render_page_view(&ws, ID, "queue").unwrap());
    assert!(before.contains("#null#"), "{before}");

    let r = run(&mut h, &mut ws, &hlc).unwrap();
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let after = text_of(h.render_page_view(&ws, ID, "queue").unwrap());
    assert!(after.contains(r#"#{"ids":["a","b"]}#"#), "{after}");
}
