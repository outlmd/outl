//! Plugin API 1.1: property writes, props in the snapshot, `today()`, page
//! views with their bridge, and the read-later hook.

use super::*;
use crate::host::tests::ws;
use crate::model::{PageViewResult, ReadLaterEvent};
use crate::permission::Permission;
use outl_actions::block;
use outl_actions::page::{self, PageKind};
use outl_core::id::NodeId;

const ID: &str = "run.x.v11";

fn manifest(caps: &str) -> PluginManifest {
    PluginManifest::parse(
        format!(
            r#"{{
            "id": "{ID}", "name": "V11", "version": "1.0.0", "api": "^1.1", "main": "i.js",
            "capabilities": [{caps}],
            "permissions": ["read-page", "write-page", "submit-op"],
            "contributes": {{
                "commands": [{{ "id": "go", "title": "Go" }}],
                "pageViews": [{{ "pageType": "Demo-Card" }}]
            }}
        }}"#
        )
        .as_bytes(),
    )
    .unwrap()
}

fn all_perms() -> PermissionSet {
    PermissionSet::new(vec![
        Permission::ReadPage,
        Permission::WritePage,
        Permission::SubmitOp,
    ])
}

fn host(caps: &str, client: &[Capability], perms: PermissionSet, js: &str) -> PluginHost {
    let mut host = PluginHost::new(client.iter().copied().collect());
    host.load_plugin(manifest(caps), js, perms, serde_json::Value::Null)
        .unwrap();
    host
}

const FULL: &[Capability] = &[
    Capability::SlashCommand,
    Capability::PageView,
    Capability::CaptureReadLater,
];
const CAPS: &str = r#""slash-command", "page-view", "capture:read-later""#;

fn page_with_block(ws: &mut Workspace, hlc: &HlcGenerator) -> (NodeId, NodeId) {
    let p = page::open_or_create(ws, hlc, "inbox", "Inbox", PageKind::Page).unwrap();
    let b = block::create_under(ws, hlc, p, Some("first")).unwrap();
    (p, b)
}

fn run(host: &mut PluginHost, ws: &mut Workspace, hlc: &HlcGenerator, cmd: &str) -> PluginRun {
    host.run_command(ws, hlc, ID, cmd).unwrap()
}

#[test]
fn set_prop_writes_and_clears_a_page_prop() {
    let (mut ws, hlc) = ws();
    page_with_block(&mut ws, &hlc);
    let js = r#"globalThis.__outl_register({ activate(ctx) {
        ctx.commands.register('go', () => ctx.page.setProp('inbox', 'url', 'https://x.test'));
        ctx.commands.register('clear', () => ctx.page.setProp('inbox', 'url', null));
    } });"#;
    let mut h = host(CAPS, FULL, all_perms(), js);
    let r = run(&mut h, &mut ws, &hlc, "go");
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let model = project::build_read_model(&ws);
    let inbox = model.pages.iter().find(|p| p.slug == "inbox").unwrap();
    assert_eq!(
        inbox.props.get("url").map(String::as_str),
        Some("https://x.test")
    );
    run(&mut h, &mut ws, &hlc, "clear");
    let model = project::build_read_model(&ws);
    let inbox = model.pages.iter().find(|p| p.slug == "inbox").unwrap();
    assert!(!inbox.props.contains_key("url"));
}

#[test]
fn set_prop_writes_a_block_prop_and_the_snapshot_carries_it() {
    let (mut ws, hlc) = ws();
    let (_, b) = page_with_block(&mut ws, &hlc);
    let js = format!(
        r#"globalThis.__outl_register({{ activate(ctx) {{
        ctx.commands.register('go', () => ctx.blocks.setProp('{b}', 'rating', '5'));
    }} }});"#
    );
    let mut h = host(CAPS, FULL, all_perms(), &js);
    let r = run(&mut h, &mut ws, &hlc, "go");
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let model = project::build_read_model(&ws);
    let blk = model.blocks.iter().find(|x| x.id == b.to_string()).unwrap();
    assert_eq!(blk.props.get("rating").map(String::as_str), Some("5"));
}

#[test]
fn a_reserved_key_is_refused_with_a_turn_error_for_every_family() {
    let (mut ws, hlc) = ws();
    let (_, b) = page_with_block(&mut ws, &hlc);
    for key in [
        "page-slug",
        "page-kind",
        "page-source",
        "page-frontmatter",
        "outl-backlinks-filter",
        "outl-section-fold-backlinks",
        "from-template",
        "source-hash",
    ] {
        let js = format!(
            r#"globalThis.__outl_register({{ activate(ctx) {{
            ctx.commands.register('go', () => {{
                ctx.page.setProp('inbox', '{key}', 'x');
                ctx.blocks.setProp('{b}', '{key}', 'x');
            }});
        }} }});"#
        );
        let mut h = host(CAPS, FULL, all_perms(), &js);
        let r = run(&mut h, &mut ws, &hlc, "go");
        assert_eq!(r.applied, 0, "{key} must not apply");
        assert_eq!(r.errors.len(), 2, "{key}: {:?}", r.errors);
        assert!(r.errors[0].contains("reserved"), "{key}: {:?}", r.errors);
    }
    // Nothing leaked into the snapshot either (`title` is the user's own).
    let model = project::build_read_model(&ws);
    assert!(model
        .pages
        .iter()
        .all(|p| p.props.keys().all(|k| k == "title")));
}

#[test]
fn set_prop_on_a_missing_page_or_a_bad_block_is_an_error_not_a_crash() {
    let (mut ws, hlc) = ws();
    page_with_block(&mut ws, &hlc);
    let js = r#"globalThis.__outl_register({ activate(ctx) {
        ctx.commands.register('go', () => {
            ctx.page.setProp('nope', 'k', 'v');
            ctx.blocks.setProp('not-an-id', 'k', 'v');
            ctx.page.setProp('inbox', 'k', 'two\nlines');
        });
    } });"#;
    let mut h = host(CAPS, FULL, all_perms(), js);
    let r = run(&mut h, &mut ws, &hlc, "go");
    assert_eq!(r.applied, 0);
    assert_eq!(r.errors.len(), 3, "{:?}", r.errors);
}

#[test]
fn set_prop_is_denied_without_write_page() {
    let (mut ws, hlc) = ws();
    page_with_block(&mut ws, &hlc);
    let js = r#"globalThis.__outl_register({ activate(ctx) {
        ctx.commands.register('go', () => ctx.page.setProp('inbox', 'k', 'v'));
    } });"#;
    let mut h = host(
        CAPS,
        FULL,
        PermissionSet::new(vec![Permission::ReadPage]),
        js,
    );
    let r = run(&mut h, &mut ws, &hlc, "go");
    assert_eq!(r.applied, 0);
    assert!(r.errors[0].contains("denied"), "{:?}", r.errors);
    let model = project::build_read_model(&ws);
    assert!(model.pages.iter().all(|p| !p.props.contains_key("k")));
}

#[test]
fn an_empty_props_map_is_left_out_of_the_snapshot_json() {
    let (mut ws, hlc) = ws();
    let (_, b) = page_with_block(&mut ws, &hlc);
    let model = project::build_read_model(&ws);
    let json = serde_json::to_string(&model.blocks).unwrap();
    assert!(!json.contains("\"props\""), "{json}");
    page::set_property(
        &mut ws,
        &hlc,
        b,
        "k",
        Some(outl_core::property::PropValue::Text("v".into())),
    )
    .unwrap();
    let json = serde_json::to_string(&project::build_read_model(&ws).blocks).unwrap();
    assert!(json.contains(r#""props":{"k":"v"}"#), "{json}");
}

#[test]
fn today_is_the_journal_slug_the_clients_use() {
    let (mut ws, hlc) = ws();
    let js = r#"globalThis.__outl_register({ activate(ctx) {
        ctx.commands.register('go', () => ctx.page.setProp(ctx.page.today(), 'seen', '1'));
        ctx.commands.register('open', () => ctx.page.open('x'));
    } });"#;
    let mut h = host(CAPS, FULL, all_perms(), js);
    let expected = outl_actions::dates::journal_slug(outl_actions::clock::today());
    assert_eq!(project::build_read_model(&ws).today, expected);
    page::open_or_create(&mut ws, &hlc, &expected, &expected, PageKind::Journal).unwrap();
    let r = run(&mut h, &mut ws, &hlc, "go");
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let model = project::build_read_model(&ws);
    let day = model.pages.iter().find(|p| p.slug == expected).unwrap();
    assert_eq!(day.props.get("seen").map(String::as_str), Some("1"));
    // `ctx.page.open` is still roadmap.
    assert!(h.run_command(&mut ws, &hlc, ID, "open").is_err());
}

const VIEW_JS: &str = r#"globalThis.__outl_register({ activate(ctx) {
    ctx.commands.register('go', (args) => {
        ctx.page.setProp((args && args.page) || 'card', 'n', String(args && args.n || 0));
    });
    ctx.views.register('demo-card', (page) => {
        if (page.props.view === 'text') { return { kind: 'text', content: 'T:' + page.title + ':' + page.blocks.length }; }
        if (page.props.view === 'none') { return null; }
        return { kind: 'rich', html: '<b>' + page.slug + ':' + (page.props.n || '-') + ':' + page.blocks.length + '</b>' };
    });
} });"#;

fn card(ws: &mut Workspace, hlc: &HlcGenerator, ty: &str) {
    let p = page::open_or_create(ws, hlc, "card", "Card", PageKind::Page).unwrap();
    page::set_property(
        ws,
        hlc,
        p,
        "type",
        Some(outl_core::property::PropValue::Text(ty.into())),
    )
    .unwrap();
    block::create_under(ws, hlc, p, Some("body")).unwrap();
}

#[test]
fn a_page_of_a_declared_type_renders_through_the_plugin() {
    let (mut ws, hlc) = ws();
    card(&mut ws, &hlc, "Demo-Card");
    let mut h = host(CAPS, FULL, all_perms(), VIEW_JS);
    assert_eq!(
        h.page_views()
            .iter()
            .map(|v| v.page_type.as_str())
            .collect::<Vec<_>>(),
        ["demo-card"]
    );
    let v = h.render_page_view(&ws, ID, "card").unwrap();
    assert_eq!(
        v,
        Some(PageViewResult::Rich {
            html: "<b>card:-:1</b>".into()
        })
    );
}

#[test]
fn a_page_of_another_type_or_a_missing_page_gets_no_view() {
    let (mut ws, hlc) = ws();
    card(&mut ws, &hlc, "other");
    let mut h = host(CAPS, FULL, all_perms(), VIEW_JS);
    assert_eq!(h.render_page_view(&ws, ID, "card").unwrap(), None);
    assert_eq!(h.render_page_view(&ws, ID, "missing").unwrap(), None);
}

#[test]
fn the_text_kind_and_a_declining_view_are_carried_faithfully() {
    let (mut ws, hlc) = ws();
    card(&mut ws, &hlc, "demo-card");
    let card_id = page::find_by_slug(&ws, "card").unwrap();
    let set = |ws: &mut Workspace, v: &str| {
        page::set_property(
            ws,
            &hlc,
            card_id,
            "view",
            Some(outl_core::property::PropValue::Text(v.into())),
        )
        .unwrap();
    };
    let mut h = host(CAPS, FULL, all_perms(), VIEW_JS);
    set(&mut ws, "text");
    assert_eq!(
        h.render_page_view(&ws, ID, "card").unwrap(),
        Some(PageViewResult::Text {
            content: "T:Card:1".into()
        })
    );
    set(&mut ws, "none");
    assert_eq!(h.render_page_view(&ws, ID, "card").unwrap(), None);
}

#[test]
fn a_plugin_without_the_page_view_capability_renders_nothing() {
    let (mut ws, hlc) = ws();
    card(&mut ws, &hlc, "demo-card");
    // The client does not offer `page-view`: the plugin loads, partially.
    let mut h = host(CAPS, &[Capability::SlashCommand], all_perms(), VIEW_JS);
    assert!(h.page_views().is_empty());
    assert_eq!(h.render_page_view(&ws, ID, "card").unwrap(), None);
}

#[test]
fn a_manifest_with_page_views_but_no_capability_is_refused() {
    let err = PluginManifest::parse(
        br#"{ "id": "run.x.nocap", "name": "N", "version": "1.0.0", "api": "^1.1", "main": "i.js",
        "capabilities": ["slash-command"],
        "contributes": { "pageViews": [{ "pageType": "a" }] } }"#,
    );
    assert!(err.is_err());
    let dup = PluginManifest::parse(
        br#"{ "id": "run.x.dup", "name": "N", "version": "1.0.0", "api": "^1.1", "main": "i.js",
        "capabilities": ["page-view"],
        "contributes": { "pageViews": [{ "pageType": "a" }, { "pageType": "A" }] } }"#,
    );
    assert!(dup.is_err());
}

#[test]
fn the_bridge_runs_a_declared_command_with_args_and_rerenders() {
    let (mut ws, hlc) = ws();
    card(&mut ws, &hlc, "demo-card");
    let mut h = host(CAPS, FULL, all_perms(), VIEW_JS);
    let out = h
        .run_bridge_command(&mut ws, &hlc, ID, "card", "go", r#"{"page":"card","n":7}"#)
        .unwrap();
    assert!(out.run.errors.is_empty(), "{:?}", out.run.errors);
    assert_eq!(
        out.view,
        Some(PageViewResult::Rich {
            html: "<b>card:7:1</b>".into()
        })
    );
}

#[test]
fn the_bridge_refuses_an_undeclared_command_oversized_args_and_a_non_object() {
    let (mut ws, hlc) = ws();
    card(&mut ws, &hlc, "demo-card");
    let mut h = host(CAPS, FULL, all_perms(), VIEW_JS);
    let before = ws.log().len();
    let undeclared = h.run_bridge_command(&mut ws, &hlc, ID, "card", "secret", "{}");
    assert!(matches!(undeclared, Err(PluginError::Refused(_))));
    let big = format!(r#"{{"x":"{}"}}"#, "a".repeat(MAX_BRIDGE_ARGS_BYTES));
    let over = h.run_bridge_command(&mut ws, &hlc, ID, "card", "go", &big);
    assert!(matches!(over, Err(PluginError::Refused(_))));
    let array = h.run_bridge_command(&mut ws, &hlc, ID, "card", "go", "[1]");
    assert!(matches!(array, Err(PluginError::Refused(_))));
    assert_eq!(ws.log().len(), before, "a refusal runs nothing");
}

#[test]
fn the_bridge_refuses_a_plugin_that_lacks_the_capability() {
    let (mut ws, hlc) = ws();
    let mut h = host(CAPS, &[Capability::SlashCommand], all_perms(), VIEW_JS);
    let r = h.run_bridge_command(&mut ws, &hlc, ID, "card", "go", "{}");
    assert!(matches!(r, Err(PluginError::Refused(_))));
}

fn event() -> ReadLaterEvent {
    ReadLaterEvent {
        capture_id: "01CAPTURE".into(),
        url: "https://example.test/a".into(),
        title: Some("A title".into()),
        asset_path: Some("assets/abc.md".into()),
        captured_at_ms: 1,
        journal: "2026-01-02".into(),
        ..Default::default()
    }
}

const RL_JS: &str = r#"globalThis.__outl_register({ activate(ctx) {
    ctx.capture.onReadLater((ev) => {
        if (ev.title === 'boom') { throw new Error('boom'); }
        ctx.page.appendTree('rl-' + ev.captureId, [{ text: ev.url + '|' + (ev.title || '') + '|' + (ev.assetPath || '') + '|' + ev.journal + '|' + (ev.error || '') }]);
    });
} });"#;

#[test]
fn a_read_later_hook_receives_the_event_and_its_intents_apply() {
    let (mut ws, hlc) = ws();
    let mut h = host(CAPS, FULL, all_perms(), RL_JS);
    assert!(h.has_read_later_handler());
    let v = h.dispatch_read_later(&mut ws, &hlc, &event()).unwrap();
    assert_eq!(v, ReadLaterVerdict::Handled);
    let model = project::build_read_model(&ws);
    let b = model
        .blocks
        .iter()
        .find(|b| b.page == "rl-01CAPTURE")
        .unwrap();
    assert_eq!(
        b.text,
        "https://example.test/a|A title|assets/abc.md|2026-01-02|"
    );
}

#[test]
fn a_failed_fetch_reaches_the_hook_with_the_error_and_the_url() {
    let (mut ws, hlc) = ws();
    let mut h = host(CAPS, FULL, all_perms(), RL_JS);
    let failed = ReadLaterEvent {
        title: None,
        asset_path: None,
        error: Some("refused: private address".into()),
        ..event()
    };
    h.dispatch_read_later(&mut ws, &hlc, &failed).unwrap();
    let model = project::build_read_model(&ws);
    let b = model
        .blocks
        .iter()
        .find(|b| b.page == "rl-01CAPTURE")
        .unwrap();
    assert!(b.text.starts_with("https://example.test/a||"), "{}", b.text);
    assert!(b.text.ends_with("refused: private address"), "{}", b.text);
}

#[test]
fn a_throwing_hook_falls_back_and_applies_nothing() {
    let (mut ws, hlc) = ws();
    let mut h = host(CAPS, FULL, all_perms(), RL_JS);
    let before = ws.log().len();
    let boom = ReadLaterEvent {
        title: Some("boom".into()),
        ..event()
    };
    let v = h.dispatch_read_later(&mut ws, &hlc, &boom).unwrap();
    assert_eq!(v, ReadLaterVerdict::Fallback);
    assert_eq!(ws.log().len(), before);
}

#[test]
fn no_handler_means_fallback_and_the_capability_is_required() {
    let (mut ws, hlc) = ws();
    let mut none = host(
        CAPS,
        FULL,
        all_perms(),
        "globalThis.__outl_register({ activate(ctx) {} });",
    );
    assert!(!none.has_read_later_handler());
    assert_eq!(
        none.dispatch_read_later(&mut ws, &hlc, &event()).unwrap(),
        ReadLaterVerdict::Fallback
    );
    // The client does not offer the capability: the hook is never called.
    let mut lacking = host(CAPS, &[Capability::SlashCommand], all_perms(), RL_JS);
    assert!(!lacking.has_read_later_handler());
    assert_eq!(
        lacking
            .dispatch_read_later(&mut ws, &hlc, &event())
            .unwrap(),
        ReadLaterVerdict::Fallback
    );
}

#[test]
fn a_hook_whose_writes_were_denied_or_that_wrote_nothing_falls_back() {
    let (mut ws, hlc) = ws();
    let before = ws.log().len();
    // `capture:read-later` without `write-page`: every intent is denied, so
    // the capture must still land as the plain line.
    let read_only = PermissionSet::new(vec![Permission::ReadPage]);
    let mut denied = host(CAPS, FULL, read_only, RL_JS);
    assert_eq!(
        denied.dispatch_read_later(&mut ws, &hlc, &event()).unwrap(),
        ReadLaterVerdict::Fallback
    );
    assert_eq!(ws.log().len(), before);
    // A hook that registered and then emitted nothing took nothing.
    let quiet =
        "globalThis.__outl_register({ activate(ctx) { ctx.capture.onReadLater(() => {}); } });";
    let mut idle = host(CAPS, FULL, all_perms(), quiet);
    assert!(idle.has_read_later_handler());
    assert_eq!(
        idle.dispatch_read_later(&mut ws, &hlc, &event()).unwrap(),
        ReadLaterVerdict::Fallback
    );
}

/// Pins the precondition `outl-tauri-shared`'s `run_read_later` relies on:
/// a hook whose writes are only partly applied answers `Fallback` and still
/// grows the log, so the caller has to re-project on the log length and not
/// on the verdict.
#[test]
fn a_partial_write_falls_back_and_still_grows_the_log() {
    let (mut ws, hlc) = ws();
    page_with_block(&mut ws, &hlc);
    let js = "globalThis.__outl_register({ activate(ctx) {
        ctx.capture.onReadLater(() => {
            ctx.page.setProp('inbox', 'seen', 'yes');
            ctx.page.setProp('inbox', 'page-slug', 'forged');
        });
    } });";
    let mut h = host(CAPS, FULL, all_perms(), js);
    let before = ws.log().len();

    let v = h.dispatch_read_later(&mut ws, &hlc, &event()).unwrap();

    assert_eq!(v, ReadLaterVerdict::Fallback);
    assert!(ws.log().len() > before, "the valid write is in the log");
    let model = project::build_read_model(&ws);
    let inbox = model.pages.iter().find(|p| p.slug == "inbox").unwrap();
    assert_eq!(inbox.props.get("seen").map(String::as_str), Some("yes"));
    assert!(!inbox.props.contains_key("page-slug"));
}

#[test]
fn a_page_view_sees_today_and_the_pages_of_the_workspace() {
    let (mut ws, hlc) = ws();
    card(&mut ws, &hlc, "demo-card");
    let js = r#"globalThis.__outl_register({ activate(ctx) {
        ctx.views.register('demo-card', () => ({
            kind: 'text',
            content: ctx.page.today() + '|' + ctx.page.list().some((p) => p.slug === 'card'),
        }));
    } });"#;
    let mut h = host(CAPS, FULL, all_perms(), js);
    let today = outl_actions::dates::journal_slug(outl_actions::clock::today());
    assert_eq!(
        h.render_page_view(&ws, ID, "card").unwrap(),
        Some(PageViewResult::Text {
            content: format!("{today}|true")
        })
    );
}
