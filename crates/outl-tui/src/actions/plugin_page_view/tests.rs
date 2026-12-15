//! The page view toggle, the rich-only note, and the read-later handoff.
//!
//! Real plugins (dev-mode, so no lockfile) run on the real Boa engine,
//! and the frame goes through `render_app`: the pure pieces pass whether
//! or not the renderer calls them.

use std::time::{Duration, Instant};

use outl_core::hlc::HlcGenerator;
use outl_core::{ActorId, Workspace};
use outl_md::reconcile_md;
use ratatui::backend::TestBackend;
use ratatui::Terminal;
use tempfile::TempDir;

use super::{Prepared, RICH_ONLY_NOTE};
use crate::state::{App, View};

const TEXT_VIEW: &str = r#"
    globalThis.__outl_register({
        activate(ctx) {
            ctx.views.register('reading-list', (page) => ({ kind: 'text', content: 'VIEW-LINE shelf' }));
        }
    });
"#;

const RICH_VIEW: &str = r#"
    globalThis.__outl_register({
        activate(ctx) {
            ctx.views.register('reading-list', (page) => ({ kind: 'rich', html: '<p>hi</p>' }));
        }
    });
"#;

fn write_plugin(root: &std::path::Path, capability: &str, extra: &str, bundle: &str) {
    let dir = root.join(".outl/plugins/_dev/p");
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = format!(
        r#"{{"id":"run.test.p","name":"P","version":"1.0.0","api":"^1.0","main":"index.js",
            "capabilities":["{capability}"],"permissions":["read-page","write-page"],
            "contributes":{{{extra}}}}}"#
    );
    std::fs::write(dir.join("plugin.json"), manifest).unwrap();
    std::fs::write(dir.join("index.js"), bundle).unwrap();
}

/// An app on a workspace holding `pages/shelf.md`, opened on it.
fn app_on(root: &TempDir, md: &str) -> App {
    let pages = root.path().join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    let path = pages.join("shelf.md");
    std::fs::write(&path, md).unwrap();
    let actor = ActorId::new();
    let mut ws = Workspace::open_in_memory(actor).unwrap();
    reconcile_md(&mut ws, &HlcGenerator::new(actor), &path, None).unwrap();
    let mut app = App::new_for_tests(
        root.path().to_path_buf(),
        ws,
        actor,
        crate::theme::default_theme(),
        false,
    )
    .unwrap();
    app.view = View::Page(path);
    app.load_current_no_autorun();
    app
}

fn screen(app: &mut App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal
        .draw(|f| crate::view::render_app(f, app))
        .expect("draw");
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect()
}

const SHELF: &str = "type:: reading-list\n\n- first book\n";

fn view_plugin_app(dir: &TempDir, bundle: &str, md: &str) -> App {
    write_plugin(
        dir.path(),
        "page-view",
        r#""pageViews":[{"pageType":"reading-list"}]"#,
        bundle,
    );
    let mut app = app_on(dir, md);
    app.load_plugins();
    app.load_current_no_autorun();
    app
}

#[test]
fn a_text_view_draws_above_the_outline_and_g_w_toggles_it() {
    let dir = TempDir::new().unwrap();
    let mut app = view_plugin_app(&dir, TEXT_VIEW, SHELF);

    let shown = screen(&mut app);
    assert!(shown.contains("VIEW-LINE shelf"), "view missing: {shown}");
    assert!(shown.contains("first book"), "outline must stay: {shown}");

    app.toggle_plugin_page_view();
    let hidden = screen(&mut app);
    assert!(!hidden.contains("VIEW-LINE shelf"), "still shown: {hidden}");
    assert!(hidden.contains("first book"));

    app.toggle_plugin_page_view();
    assert!(screen(&mut app).contains("VIEW-LINE shelf"));
}

#[test]
fn a_rich_only_view_keeps_the_outline_and_says_why() {
    let dir = TempDir::new().unwrap();
    let mut app = view_plugin_app(&dir, RICH_VIEW, SHELF);

    let shown = screen(&mut app);
    assert!(shown.contains(RICH_ONLY_NOTE), "note missing: {shown}");
    assert!(shown.contains("first book"));

    app.toggle_plugin_page_view();
    assert!(
        app.status.contains("rich view"),
        "the chord must explain itself, got {:?}",
        app.status
    );
}

#[test]
fn a_page_of_another_type_has_no_view() {
    let dir = TempDir::new().unwrap();
    let mut app = view_plugin_app(&dir, TEXT_VIEW, "type:: note\n\n- first book\n");

    assert!(!screen(&mut app).contains("VIEW-LINE shelf"));
    app.toggle_plugin_page_view();
    assert_eq!(app.status, "no plugin view for this page");
}

const READ_LATER_URL: &str = "http://127.0.0.1:9/article";

/// A hook that takes the capture: it writes a page for it.
const TAKES_IT: &str = "ctx.page.appendTree('saved', [{ text: ev.url }]);";

fn read_later_app(dir: &TempDir, hook: &str) -> (App, std::path::PathBuf) {
    let bundle = format!(
        "globalThis.__outl_register({{ activate(ctx) {{ ctx.capture.onReadLater((ev) => {{ {hook} }}); }} }});"
    );
    write_plugin(dir.path(), "capture:read-later", "", &bundle);
    let mut app = app_on(dir, "- one\n");
    app.load_plugins();
    let inbox = outl_actions::capture::inbox_in_workspace(dir.path());
    outl_actions::capture::write_read_later(
        &inbox,
        READ_LATER_URL,
        "test",
        chrono::Utc::now().timestamp_millis(),
    )
    .unwrap();
    (app, inbox)
}

fn inbox_files(inbox: &std::path::Path) -> usize {
    std::fs::read_dir(inbox).map(|rd| rd.count()).unwrap_or(0)
}

fn journals(dir: &TempDir) -> String {
    std::fs::read_dir(dir.path().join("journals"))
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter_map(|e| std::fs::read_to_string(e.path()).ok())
                .collect::<String>()
        })
        .unwrap_or_default()
}

/// Poll the way the event loop does until the worker's result is spent.
fn settle(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while app.plugin_view.read_later.is_some() {
        assert!(Instant::now() < deadline, "the fetch never reported");
        app.poll_read_later();
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn launch_never_waits_for_a_read_later_fetch() {
    let dir = TempDir::new().unwrap();
    let (mut app, inbox) = read_later_app(&dir, "");

    app.drain_capture_inbox();

    assert!(
        app.plugin_view.read_later.is_some(),
        "the fetch runs on a worker, polled by the event loop"
    );
    assert_eq!(inbox_files(&inbox), 1, "the link waits in the inbox");
    assert!(
        !journals(&dir).contains(READ_LATER_URL),
        "nothing landed yet"
    );
    settle(&mut app);
}

#[test]
fn a_handled_link_deletes_its_file_and_lands_no_line() {
    let dir = TempDir::new().unwrap();
    let (mut app, inbox) = read_later_app(&dir, TAKES_IT);

    app.drain_capture_inbox();
    settle(&mut app);

    assert_eq!(inbox_files(&inbox), 0, "handled: the file goes");
    assert!(!journals(&dir).contains(READ_LATER_URL), "no plain line");
}

#[test]
fn a_hook_that_writes_nothing_did_not_take_the_link() {
    let dir = TempDir::new().unwrap();
    let (mut app, inbox) = read_later_app(&dir, "");

    app.drain_capture_inbox();
    settle(&mut app);

    assert_eq!(inbox_files(&inbox), 0);
    assert!(
        journals(&dir).contains(READ_LATER_URL),
        "a hook that wrote nothing must not swallow the capture"
    );
}

#[test]
fn a_hook_that_throws_falls_back_to_the_plain_line() {
    let dir = TempDir::new().unwrap();
    let (mut app, inbox) = read_later_app(&dir, "throw new Error('boom');");

    app.drain_capture_inbox();
    settle(&mut app);

    assert_eq!(inbox_files(&inbox), 0);
    assert!(
        journals(&dir).contains(READ_LATER_URL),
        "the capture must land as the line, got {:?}",
        journals(&dir)
    );
}

#[test]
fn a_fetch_that_never_reports_leaves_the_file_for_the_next_launch() {
    let dir = TempDir::new().unwrap();
    let (mut app, inbox) = read_later_app(&dir, "");
    let (tx, rx) = std::sync::mpsc::channel::<Prepared>();
    drop(tx);
    app.plugin_view.read_later = Some(rx);

    app.poll_read_later();

    assert!(app.plugin_view.read_later.is_none());
    assert_eq!(inbox_files(&inbox), 1, "retry next launch");
}

#[test]
fn without_a_handler_a_link_lands_as_a_line_immediately() {
    let dir = TempDir::new().unwrap();
    let mut app = app_on(&dir, "- one\n");
    let inbox = outl_actions::capture::inbox_in_workspace(dir.path());
    outl_actions::capture::write_read_later(
        &inbox,
        READ_LATER_URL,
        "test",
        chrono::Utc::now().timestamp_millis(),
    )
    .unwrap();

    app.drain_capture_inbox();

    assert!(app.plugin_view.read_later.is_none());
    assert_eq!(inbox_files(&inbox), 0);
    assert!(journals(&dir).contains(READ_LATER_URL));
}
