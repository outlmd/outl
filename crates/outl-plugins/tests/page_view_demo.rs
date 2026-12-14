//! The Page View Demo example's **shipped bundle**, end to end through the real
//! Boa engine and the public `PluginHost` API.
//!
//! The unit tests next to the host pin each 1.1 piece
//! on its own, with a hand-written plugin. This is the other half: the bundle a
//! user actually installs, driven the way a client drives it. A command through
//! the palette and through the bridge, a view, `today()`, and a read-later
//! event delivered twice.

use outl_actions::page::{self, PageKind};
use outl_actions::{clock, dates};
use outl_core::hlc::HlcGenerator;
use outl_core::id::{ActorId, NodeId};
use outl_core::property::PropValue;
use outl_core::workspace::Workspace;
use outl_plugins::{
    Capability, PageViewResult, Permission, PermissionSet, PluginError, PluginHost, PluginManifest,
    ReadLaterEvent, ReadLaterVerdict, MAX_BRIDGE_ARGS_BYTES,
};

const MANIFEST: &[u8] = include_bytes!("../../../examples/page-view-demo/plugin.json");
const BUNDLE: &str = include_str!("../../../examples/page-view-demo/index.js");
const ID: &str = "app.outl.examples.page-view-demo";
const CARD: &str = "my-card";

fn workspace() -> (Workspace, HlcGenerator) {
    let actor = ActorId::new();
    (
        Workspace::open_in_memory(actor).expect("in-memory workspace"),
        HlcGenerator::new(actor),
    )
}

/// A client that implements every capability the demo declares.
fn host() -> PluginHost {
    host_with([
        Capability::SlashCommand,
        Capability::PageView,
        Capability::CaptureReadLater,
    ])
}

fn host_with<const N: usize>(caps: [Capability; N]) -> PluginHost {
    let mut host = PluginHost::new(caps.into_iter().collect());
    let manifest = PluginManifest::parse(MANIFEST).expect("the example manifest parses");
    let perms = PermissionSet::new(manifest.permissions.clone());
    host.load_plugin(manifest, BUNDLE, perms, serde_json::json!({}))
        .expect("the shipped bundle loads into Boa");
    host
}

/// A `type:: demo-card` page called `slug`.
fn card(ws: &mut Workspace, hlc: &HlcGenerator, slug: &str) -> NodeId {
    let id = page::open_or_create(ws, hlc, slug, slug, PageKind::Page).expect("page");
    set(ws, hlc, id, "type", "demo-card");
    id
}

fn set(ws: &mut Workspace, hlc: &HlcGenerator, node: NodeId, key: &str, value: &str) {
    page::set_property(ws, hlc, node, key, Some(PropValue::Text(value.into()))).expect("set prop");
}

fn prop(ws: &Workspace, slug: &str, key: &str) -> Option<String> {
    let root = page::find_by_slug(ws, slug)?;
    page::read_text_prop(ws, root, key)
}

fn texts_under(ws: &Workspace, slug: &str) -> Vec<String> {
    let root = page::find_by_slug(ws, slug).expect("page exists");
    let mut out = Vec::new();
    outl_actions::tree::walk_subtree(ws, root, |id| {
        out.extend(ws.block_text(id));
        true
    });
    out
}

fn rich_html(view: Option<PageViewResult>) -> String {
    match view {
        Some(PageViewResult::Rich { html }) => html,
        other => panic!("expected a rich view, got {other:?}"),
    }
}

fn event(capture_id: &str) -> ReadLaterEvent {
    ReadLaterEvent {
        capture_id: capture_id.into(),
        url: "https://example.org/posts/rust".into(),
        title: Some("Rust Notes".into()),
        excerpt: Some("A short excerpt.".into()),
        asset_path: Some("assets/abc123.md".into()),
        word_count: Some(420),
        captured_at_ms: 1_700_000_000_000,
        journal: dates::journal_slug(clock::today()),
        ..ReadLaterEvent::default()
    }
}

fn pages_with_capture_id(ws: &Workspace, capture_id: &str) -> Vec<String> {
    page::list_all(ws)
        .into_iter()
        .filter(|m| prop(ws, &m.slug, "capture-id").as_deref() == Some(capture_id))
        .map(|m| m.slug)
        .collect()
}

#[test]
fn the_example_declares_what_the_tests_below_rely_on() {
    let m = PluginManifest::parse(MANIFEST).unwrap();
    assert_eq!(m.contributes.page_views[0].page_type, "demo-card");
    assert!(m.capabilities.contains(&Capability::PageView));
    assert!(m.capabilities.contains(&Capability::CaptureReadLater));
    assert!(m.permissions.contains(&Permission::WritePage));
    assert!(host()
        .page_views()
        .iter()
        .any(|v| v.page_type == "demo-card"));
}

#[test]
fn bump_from_the_palette_shows_up_in_the_prop_and_the_view() {
    let (mut ws, hlc) = workspace();
    card(&mut ws, &hlc, CARD);
    let mut host = host();

    let run = host.run_command(&mut ws, &hlc, ID, "bump").expect("bump");
    assert!(run.errors.is_empty(), "{:?}", run.errors);
    assert_eq!(prop(&ws, CARD, "count").as_deref(), Some("1"));

    // The next turn's snapshot carries the value the last turn wrote.
    host.run_command(&mut ws, &hlc, ID, "bump").expect("bump");
    assert_eq!(prop(&ws, CARD, "count").as_deref(), Some("2"));

    let html = rich_html(host.render_page_view(&ws, ID, CARD).unwrap());
    assert!(html.contains(r#"<div class="count">2</div>"#), "{html}");
}

#[test]
fn bump_with_no_card_says_so_and_writes_nothing() {
    let (mut ws, hlc) = workspace();
    let mut host = host();
    let run = host.run_command(&mut ws, &hlc, ID, "bump").expect("bump");
    assert_eq!(run.applied, 0);
    assert!(run.notifications[0].contains("demo-card"), "{run:?}");
}

#[test]
fn the_view_is_rich_and_its_button_posts_a_declared_command() {
    let (mut ws, hlc) = workspace();
    card(&mut ws, &hlc, CARD);
    let node = page::find_by_slug(&ws, CARD).unwrap();
    set(&mut ws, &hlc, node, "owner", "<script>alert(1)</script>");
    let html = rich_html(host().render_page_view(&ws, ID, CARD).unwrap());

    assert!(html.contains("outl:command"), "{html}");
    assert!(html.contains(r#"command: "bump""#), "{html}");
    assert!(
        html.contains(r#"<button id="bump" data-page="my-card">"#),
        "{html}"
    );
    // A property value is page content, not markup.
    assert!(!html.contains("<script>alert(1)"), "{html}");
    assert!(html.contains("&lt;script&gt;alert(1)"), "{html}");
}

#[test]
fn a_page_that_asks_for_text_gets_the_text_kind() {
    let (mut ws, hlc) = workspace();
    let node = card(&mut ws, &hlc, CARD);
    set(&mut ws, &hlc, node, "view", "text");
    set(&mut ws, &hlc, node, "count", "7");
    match host().render_page_view(&ws, ID, CARD).unwrap() {
        Some(PageViewResult::Text { content }) => {
            assert!(content.contains("count: 7"), "{content}");
        }
        other => panic!("expected a text view, got {other:?}"),
    }
}

#[test]
fn a_page_of_another_type_or_a_client_without_page_view_gets_no_view() {
    let (mut ws, hlc) = workspace();
    card(&mut ws, &hlc, CARD);
    page::open_or_create(&mut ws, &hlc, "plain", "plain", PageKind::Page).unwrap();
    assert!(host().render_page_view(&ws, ID, "plain").unwrap().is_none());

    let mut without = host_with([Capability::SlashCommand]);
    assert!(without.render_page_view(&ws, ID, CARD).unwrap().is_none());
    assert!(without.page_views().is_empty());
}

#[test]
fn the_bridge_runs_a_declared_command_with_its_args_and_rerenders() {
    let (mut ws, hlc) = workspace();
    card(&mut ws, &hlc, "a-card");
    card(&mut ws, &hlc, "b-card");
    let mut host = host();

    let out = host
        .run_bridge_command(&mut ws, &hlc, ID, "b-card", "bump", r#"{"page":"b-card"}"#)
        .expect("bridge");
    assert!(out.run.errors.is_empty(), "{:?}", out.run.errors);
    assert_eq!(prop(&ws, "b-card", "count").as_deref(), Some("1"));
    assert_eq!(prop(&ws, "a-card", "count"), None);
    assert!(rich_html(out.view).contains(r#"<div class="count">1</div>"#));

    // `{}` is what the view sends when it has nothing to say: first card wins.
    host.run_bridge_command(&mut ws, &hlc, ID, "a-card", "bump", "{}")
        .expect("bridge");
    assert_eq!(prop(&ws, "a-card", "count").as_deref(), Some("1"));
}

#[test]
fn the_bridge_refuses_what_the_manifest_does_not_declare() {
    let (mut ws, hlc) = workspace();
    card(&mut ws, &hlc, CARD);
    let mut host = host();
    let mut run =
        |command: &str, args: &str| host.run_bridge_command(&mut ws, &hlc, ID, CARD, command, args);

    assert!(matches!(run("rm-rf", "{}"), Err(PluginError::Refused(_))));
    assert!(matches!(run("bump", "[1]"), Err(PluginError::Refused(_))));
    let big = format!(r#"{{"x":"{}"}}"#, "a".repeat(MAX_BRIDGE_ARGS_BYTES));
    assert!(matches!(run("bump", &big), Err(PluginError::Refused(_))));
    assert_eq!(prop(&ws, CARD, "count"), None, "a refusal runs nothing");

    // The command's own check: a page that is not a demo card is not touched.
    let (mut ws, hlc) = workspace();
    card(&mut ws, &hlc, CARD);
    page::open_or_create(&mut ws, &hlc, "plain", "plain", PageKind::Page).unwrap();
    let out = host
        .run_bridge_command(&mut ws, &hlc, ID, CARD, "bump", r#"{"page":"plain"}"#)
        .expect("runs, but changes nothing");
    assert_eq!(out.run.applied, 0);
    assert_eq!(prop(&ws, "plain", "count"), None);
    assert_eq!(prop(&ws, CARD, "count"), None);
}

#[test]
fn today_is_the_slug_clients_open_as_todays_journal() {
    let (mut ws, hlc) = workspace();
    card(&mut ws, &hlc, CARD);
    // A client opens today's journal before anything runs; the plugin only
    // appends to it. (`appendTree` on a missing slug makes a plain page.)
    page::open_today(&mut ws, &hlc).expect("today's journal");
    let mut host = host();
    let run = host
        .run_command(&mut ws, &hlc, ID, "log-today")
        .expect("log-today");
    assert!(run.errors.is_empty(), "{:?}", run.errors);

    let today = dates::journal_slug(clock::today());
    let root = page::find_by_slug(&ws, &today).expect("today's journal page exists");
    assert_eq!(page::page_meta(&ws, root).unwrap().kind, PageKind::Journal);
    assert_eq!(texts_under(&ws, &today), ["Demo cards: 1, bumped 0 times"]);
}

#[test]
fn a_read_later_event_creates_the_page_once_even_when_delivered_twice() {
    let (mut ws, hlc) = workspace();
    let mut host = host();
    assert!(host.has_read_later_handler());
    let ev = event("01HZZZZZZZZZZZZZZZZZZZABCD");

    let first = host
        .dispatch_read_later(&mut ws, &hlc, &ev)
        .expect("dispatch");
    assert_eq!(first, ReadLaterVerdict::Handled);
    // The replay writes nothing, which is "not taken": the drain lands the
    // plain line rather than trusting a hook that did no work.
    let again = host
        .dispatch_read_later(&mut ws, &hlc, &ev)
        .expect("dispatch");
    assert_eq!(again, ReadLaterVerdict::Fallback);

    let pages = pages_with_capture_id(&ws, &ev.capture_id);
    assert_eq!(pages.len(), 1, "a replay must not file the article twice");
    let slug = &pages[0];
    assert_eq!(slug, "rust-notes-zzabcd");
    assert_eq!(
        prop(&ws, slug, "url").as_deref(),
        Some("https://example.org/posts/rust")
    );
    assert_eq!(prop(&ws, slug, "title").as_deref(), Some("Rust Notes"));
    assert_eq!(
        prop(&ws, slug, "asset").as_deref(),
        Some("assets/abc123.md")
    );
    assert_eq!(prop(&ws, slug, "error"), None);
    assert_eq!(prop(&ws, slug, "type").as_deref(), Some("demo-card"));
    // The page body links the article and keeps the excerpt.
    let body = texts_under(&ws, slug);
    let links = body
        .iter()
        .filter(|t| t.contains("assets/abc123.md"))
        .count();
    assert_eq!(
        links, 1,
        "the replay must not append the body twice: {body:?}"
    );

    // A different capture of the same URL is a different page.
    let other = event("01HZZZZZZZZZZZZZZZZZZZEFGH");
    host.dispatch_read_later(&mut ws, &hlc, &other)
        .expect("dispatch");
    assert_eq!(pages_with_capture_id(&ws, &other.capture_id).len(), 1);
}

#[test]
fn a_failed_fetch_still_files_the_url_with_the_error() {
    let (mut ws, hlc) = workspace();
    let mut host = host();
    let ev = ReadLaterEvent {
        capture_id: "01HZZZZZZZZZZZZZZZZZZZERRR".into(),
        url: "https://example.org/gone".into(),
        error: Some("HTTP 404".into()),
        captured_at_ms: 1_700_000_000_000,
        journal: dates::journal_slug(clock::today()),
        ..ReadLaterEvent::default()
    };
    let verdict = host
        .dispatch_read_later(&mut ws, &hlc, &ev)
        .expect("dispatch");
    assert_eq!(verdict, ReadLaterVerdict::Handled);

    let pages = pages_with_capture_id(&ws, &ev.capture_id);
    assert_eq!(pages.len(), 1);
    assert_eq!(
        prop(&ws, &pages[0], "url").as_deref(),
        Some("https://example.org/gone")
    );
    assert_eq!(prop(&ws, &pages[0], "error").as_deref(), Some("HTTP 404"));
    assert_eq!(prop(&ws, &pages[0], "asset"), None);
}

#[test]
fn without_the_capability_the_capture_falls_back_to_the_journal_line() {
    let (mut ws, hlc) = workspace();
    let mut host = host_with([Capability::SlashCommand, Capability::PageView]);
    assert!(!host.has_read_later_handler());
    let verdict = host
        .dispatch_read_later(&mut ws, &hlc, &event("01HZZZZZZZZZZZZZZZZZZZNOPE"))
        .expect("dispatch");
    assert_eq!(verdict, ReadLaterVerdict::Fallback);
}
