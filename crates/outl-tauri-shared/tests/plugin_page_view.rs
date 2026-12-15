//! The plugin thread's page-view, bridge and read-later requests, against a
//! real `PluginService` and a dev plugin.
//!
//! The host's own rules (what the bridge accepts, what a view may see) are
//! `outl-plugins`' to test. This pins what the thread adds: the cheap
//! lookup that skips pages with no view, the DTO, and the cached read-later
//! answer the IPC thread reads without a round trip.

use std::path::Path;
use std::sync::Arc;

use outl_actions::{append_block, open_or_create_page, set_property, PageKind};
use outl_core::hlc::HlcGenerator;
use outl_core::id::ActorId;
use outl_core::property::PropValue;
use outl_core::workspace::Workspace;
use outl_plugins::{Capability, ClientCapabilities, ReadLaterEvent, ReadLaterVerdict};
use outl_tauri_shared::PluginService;
use parking_lot::Mutex;
use tempfile::TempDir;

/// A bundle whose read-later hook is `hook` (a JS function body over `ev`).
fn bundle(hook: &str) -> String {
    format!(
        r#"
    globalThis.__outl_register({{
        activate(ctx) {{
            ctx.views.register('reading', (page) => ({{
                kind: 'rich',
                html: '<p>' + page.slug + '</p>',
            }}));
            ctx.commands.register('bump', (args) => {{
                ctx.ui.notify('bumped ' + (args && args.n));
            }});
            ctx.capture.onReadLater((ev) => {{ {hook} }});
        }}
    }});
"#
    )
}

const APPEND_HOOK: &str = "ctx.page.appendTree('saved', [{ text: ev.url }]);";

fn capabilities() -> ClientCapabilities {
    [
        Capability::SlashCommand,
        Capability::PageView,
        Capability::CaptureReadLater,
    ]
    .into_iter()
    .collect()
}

fn write_plugin(root: &Path, bundle: &str) {
    let dir = root.join(".outl/plugins/_dev/reader");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("plugin.json"),
        r#"{
            "id": "run.avelino.reader",
            "name": "Reader",
            "version": "1.0.0",
            "api": "^1.0",
            "main": "index.js",
            "capabilities": ["slash-command", "page-view", "capture:read-later"],
            "permissions": ["read-page", "write-page", "submit-op", "read-op-log"],
            "contributes": {
                "commands": [{ "id": "bump", "title": "Bump" }],
                "pageViews": [{ "pageType": "reading" }]
            }
        }"#,
    )
    .unwrap();
    std::fs::write(dir.join("index.js"), bundle).unwrap();
}

/// A service over an open workspace with a typed page (`shelf`), an untyped
/// one (`plain`) and the plugin installed.
fn service(root: &Path) -> PluginService {
    service_with(root, APPEND_HOOK)
}

/// [`service`] with a read-later hook of the test's choosing.
fn service_with(root: &Path, hook: &str) -> PluginService {
    write_plugin(root, &bundle(hook));
    std::fs::create_dir_all(root.join("ops")).unwrap();
    std::fs::create_dir_all(root.join("pages")).unwrap();
    let actor = ActorId::new();
    let hlc = HlcGenerator::new(actor);
    let storage = outl_core::storage::JsonlStorage::open(root.join("ops"), actor).unwrap();
    let mut ws =
        Workspace::open_with_storage(actor, Box::new(storage), Some(root.to_path_buf())).unwrap();
    let shelf = open_or_create_page(&mut ws, &hlc, "shelf", "Shelf", PageKind::Page).unwrap();
    set_property(
        &mut ws,
        &hlc,
        shelf,
        "type",
        Some(PropValue::Text("Reading".into())),
    )
    .unwrap();
    append_block(&mut ws, &hlc, Some(shelf), Some("a block")).unwrap();
    let plain = open_or_create_page(&mut ws, &hlc, "plain", "Plain", PageKind::Page).unwrap();
    append_block(&mut ws, &hlc, Some(plain), Some("another")).unwrap();

    PluginService::spawn(
        "desktop",
        capabilities,
        Arc::new(Mutex::new(Some(ws))),
        root.to_path_buf(),
        hlc,
    )
}

#[test]
fn a_page_of_the_declared_type_comes_back_as_its_view() {
    let dir = TempDir::new().unwrap();
    let plugins = service(dir.path());

    let view = plugins.page_view("shelf".into()).expect("a view");

    assert_eq!(view.plugin_id, "run.avelino.reader");
    assert_eq!(view.page_type, "reading", "the declared type, lowercase");
    assert_eq!(view.kind, "rich");
    assert_eq!(view.html.as_deref(), Some("<p>shelf</p>"));
    assert_eq!(view.content, None);
    assert_eq!(view.commands, vec!["bump".to_string()]);
}

#[test]
fn every_other_page_keeps_its_outline() {
    let dir = TempDir::new().unwrap();
    let plugins = service(dir.path());

    assert!(plugins.page_view("plain".into()).is_none(), "no type::");
    assert!(plugins.page_view("missing".into()).is_none(), "no page");
}

#[test]
fn a_bridge_command_runs_and_hands_back_the_view_after_it() {
    let dir = TempDir::new().unwrap();
    let plugins = service(dir.path());

    let out = plugins
        .bridge_command(
            "run.avelino.reader".into(),
            "shelf".into(),
            "bump".into(),
            r#"{"n": 3}"#.into(),
        )
        .expect("a declared command runs");

    assert_eq!(out.run.notifications, vec!["bumped 3".to_string()]);
    let view = out.view.expect("the re-rendered view");
    assert_eq!(view.html.as_deref(), Some("<p>shelf</p>"));
    assert_eq!(view.commands, vec!["bump".to_string()]);
}

#[test]
fn the_bridge_refuses_what_the_host_refuses_and_runs_nothing() {
    let dir = TempDir::new().unwrap();
    let plugins = service(dir.path());
    let call = |command: &str, args: &str| {
        plugins.bridge_command(
            "run.avelino.reader".into(),
            "shelf".into(),
            command.into(),
            args.into(),
        )
    };

    let undeclared = call("rm-rf", "{}").unwrap_err();
    assert!(undeclared.contains("does not declare"), "{undeclared}");
    let not_an_object = call("bump", "[1]").unwrap_err();
    assert!(not_an_object.contains("JSON object"), "{not_an_object}");
    let oversized = call("bump", &format!("{{\"n\": \"{}\"}}", "x".repeat(20_000))).unwrap_err();
    assert!(oversized.contains("limit"), "{oversized}");
    assert!(plugins
        .bridge_command("nobody".into(), "shelf".into(), "bump".into(), "{}".into())
        .is_err());
}

#[test]
fn the_read_later_answer_is_cached_by_the_load_and_never_guessed_before_it() {
    let dir = TempDir::new().unwrap();
    let plugins = service(dir.path());

    // Not loaded yet: unknown, which is not "no".
    assert_eq!(plugins.read_later_handler_cached(), None);

    assert!(plugins.has_read_later_handler(), "asking loads the host");
    assert_eq!(
        plugins.read_later_handler_cached(),
        Some(true),
        "and the answer is now one atomic read away"
    );
}

#[test]
fn a_read_later_event_reaches_the_hook_and_is_handled() {
    let dir = TempDir::new().unwrap();
    let plugins = service(dir.path());
    let event = ReadLaterEvent {
        capture_id: "01J".into(),
        url: "https://example.test/a".into(),
        captured_at_ms: 1,
        journal: "2026-01-01".into(),
        ..ReadLaterEvent::default()
    };

    let delivery = plugins.read_later(event).expect("a decision");

    assert_eq!(delivery.verdict, ReadLaterVerdict::Handled);
    assert!(!delivery.asset_in_use, "no asset, nothing in use");
}

#[test]
fn a_service_with_no_workspace_decides_nothing() {
    // `Err`, not `Fallback`: the drain keeps the file on an `Err`, and a
    // capture whose workspace is not open yet must wait, not land blind.
    let dir = TempDir::new().unwrap();
    let actor = ActorId::new();
    let plugins = PluginService::spawn(
        "desktop",
        capabilities,
        Arc::new(Mutex::new(None)),
        dir.path().to_path_buf(),
        HlcGenerator::new(actor),
    );

    assert!(plugins.read_later(ReadLaterEvent::default()).is_err());
    assert!(plugins.page_view("shelf".into()).is_none());
}

const ASSET: &str = "assets/0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef.md";

fn event_with_asset() -> ReadLaterEvent {
    ReadLaterEvent {
        capture_id: "01J".into(),
        url: "https://example.test/a".into(),
        asset_path: Some(ASSET.into()),
        captured_at_ms: 1,
        journal: "2026-01-01".into(),
        ..ReadLaterEvent::default()
    }
}

/// One write applied and one refused (a reserved key): the verdict is
/// `Fallback`, but the applied write is in the op log, so the thread has
/// to put it in the `.md` too, or the next projection of that page would
/// not agree with the log.
#[test]
fn a_partial_write_that_falls_back_is_still_reprojected() {
    let dir = TempDir::new().unwrap();
    let plugins = service_with(
        dir.path(),
        "ctx.page.setProp('plain', 'seen', 'yes'); ctx.page.setProp('plain', 'page-slug', 'forged');",
    );
    let delivery = plugins.read_later(event_with_asset()).expect("a decision");

    assert_eq!(delivery.verdict, ReadLaterVerdict::Fallback);
    let md = std::fs::read_to_string(dir.path().join("pages/plain.md")).expect("projected");
    assert!(
        md.contains("seen:: yes"),
        "the applied write reached the .md: {md}"
    );
    assert!(!md.contains("forged"), "the refused write did not: {md}");
}

#[test]
fn a_declined_capture_reports_whether_the_workspace_references_its_asset() {
    let dir = TempDir::new().unwrap();

    // The hook wrote the asset's path into a property, then a refused key.
    let kept = service_with(
        dir.path(),
        "ctx.page.setProp('plain', 'asset', ev.assetPath); ctx.page.setProp('plain', 'page-slug', 'x');",
    );
    let referenced = kept.read_later(event_with_asset()).expect("a decision");
    assert_eq!(referenced.verdict, ReadLaterVerdict::Fallback);
    assert!(referenced.asset_in_use, "a property names the asset");

    // A hook that took nothing leaves the asset an orphan.
    let other = TempDir::new().unwrap();
    let idle = service_with(other.path(), "");
    let orphan = idle.read_later(event_with_asset()).expect("a decision");
    assert_eq!(orphan.verdict, ReadLaterVerdict::Fallback);
    assert!(!orphan.asset_in_use);
}
