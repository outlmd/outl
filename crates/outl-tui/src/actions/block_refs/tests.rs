//! `g b` and the count it explains: the chord, the overlay's keys, the
//! jump, the zero-refs answer, and the count drawn at the end of a row.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use outl_core::id::NodeId;
use ratatui::backend::TestBackend;
use ratatui::Terminal;
use tempfile::TempDir;

use crate::actions::page_test_support::{fresh_app, press};
use crate::state::{App, Overlay, View};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

/// `target` holds a cited block and one nobody cites. `a` cites the
/// first twice inside one block, `b` through a nested block and an
/// embed: three distinct citing blocks. The view is left on `target`
/// with the cited block selected.
fn graph() -> (App, TempDir) {
    let (mut app, dir) = fresh_app();
    let hlc = app.hlc.clone();
    let mk = |app: &mut App, slug: &str, title: &str| {
        outl_actions::open_or_create_page(
            &mut app.workspace,
            &hlc,
            slug,
            title,
            outl_actions::PageKind::Page,
        )
        .unwrap()
    };
    let block = |app: &mut App, parent: NodeId, text: &str| {
        outl_actions::append_block(&mut app.workspace, &hlc, Some(parent), Some(text)).unwrap()
    };
    let project = |app: &App, page: NodeId| {
        outl_actions::apply_page_md_with_sidecar_guarded(&app.workspace, &app.workspace_root, page)
            .unwrap();
    };

    let target = mk(&mut app, "target", "Target");
    let cited = block(&mut app, target, "the block everyone cites");
    block(&mut app, target, "nobody cites me");
    project(&app, target);
    let handle = outl_actions::index::derive(&app.workspace, &app.workspace_root)
        .block_by_id(cited)
        .expect("the cited block is indexed")
        .ref_handle
        .clone();

    let a = mk(&mut app, "a", "Alpha");
    block(
        &mut app,
        a,
        &format!("twice (({handle})) and again (({handle}))"),
    );
    project(&app, a);
    let b = mk(&mut app, "b", "Beta");
    let parent = block(&mut app, b, "context line");
    block(&mut app, parent, &format!("nested (({handle}))"));
    block(&mut app, b, &format!("!(({handle}))"));
    project(&app, b);

    app.index = outl_md::index::WorkspaceIndex::build(&app.workspace_root);
    // `App::new` started a build of its own; this one replaces it.
    app.index_rx = None;
    app.open_path(app.workspace_root.join("pages/target.md"))
        .unwrap();
    app.selected = 0;
    (app, dir)
}

fn paint(app: &mut App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal.draw(|f| crate::view::render_app(f, app)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    buffer
        .content()
        .chunks(usize::from(buffer.area.width))
        .map(|row| row.iter().map(|c| c.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn rows(app: &App) -> usize {
    match &app.overlay {
        Some(Overlay::BlockRefs(s)) => s.rows.len(),
        other => panic!("expected the block-refs overlay, got {other:?}"),
    }
}

fn selected(app: &App) -> usize {
    match &app.overlay {
        Some(Overlay::BlockRefs(s)) => s.selected,
        other => panic!("expected the block-refs overlay, got {other:?}"),
    }
}

#[test]
fn g_b_lists_every_distinct_citing_block() {
    let (mut app, _dir) = graph();
    press(&mut app, 'g');
    press(&mut app, 'b');
    assert_eq!(rows(&app), 3, "a block citing twice is still one row");
}

#[test]
fn the_overlay_names_the_page_the_breadcrumb_and_the_text() {
    let (mut app, _dir) = graph();
    press(&mut app, 'g');
    press(&mut app, 'b');
    let screen = paint(&mut app);
    assert!(screen.contains("Alpha"), "no page title: {screen}");
    assert!(screen.contains("Beta"), "no page title: {screen}");
    assert!(
        screen.contains("context line"),
        "the nested citer lost its breadcrumb: {screen}"
    );
    assert!(screen.contains("nested ("), "no citing text: {screen}");
}

#[test]
fn a_block_nobody_cites_says_so_and_opens_no_overlay() {
    let (mut app, _dir) = graph();
    app.selected = 1;
    press(&mut app, 'g');
    press(&mut app, 'b');
    assert!(app.overlay.is_none());
    assert_eq!(app.status, "No blocks reference this block");
}

#[test]
fn the_keys_move_and_clamp_the_highlight() {
    let (mut app, _dir) = graph();
    press(&mut app, 'g');
    press(&mut app, 'b');
    for code in [
        KeyCode::Char('j'),
        KeyCode::Down,
        KeyCode::Down,
        KeyCode::Down,
    ] {
        crate::input::handle_overlay_key(&mut app, key(code)).unwrap();
    }
    assert_eq!(selected(&app), 2, "the highlight ran past the last row");
    for code in [KeyCode::Char('k'), KeyCode::Up] {
        crate::input::handle_overlay_key(&mut app, key(code)).unwrap();
    }
    assert_eq!(selected(&app), 0);
    crate::input::handle_overlay_key(&mut app, key(KeyCode::Up)).unwrap();
    assert_eq!(selected(&app), 0, "the highlight ran above the first row");
}

#[test]
fn esc_closes_without_moving() {
    let (mut app, _dir) = graph();
    press(&mut app, 'g');
    press(&mut app, 'b');
    crate::input::handle_overlay_key(&mut app, key(KeyCode::Esc)).unwrap();
    assert!(app.overlay.is_none());
    assert!(matches!(&app.view, View::Page(p) if p.ends_with("pages/target.md")));
}

#[test]
fn enter_lands_on_the_citing_block_on_its_own_page() {
    let (mut app, _dir) = graph();
    press(&mut app, 'g');
    press(&mut app, 'b');
    // Rows are by page then outline order: a, then b's nested block.
    crate::input::handle_overlay_key(&mut app, key(KeyCode::Down)).unwrap();
    crate::input::handle_overlay_key(&mut app, key(KeyCode::Enter)).unwrap();

    assert!(app.overlay.is_none());
    assert!(
        matches!(&app.view, View::Page(p) if p.ends_with("pages/b.md")),
        "opened {:?}",
        app.view
    );
    assert_eq!(app.selected, 1, "the cursor is not on the nested block");
    assert!(
        app.current_block_text().starts_with("nested (("),
        "landed on {:?}",
        app.current_block_text()
    );
}

#[test]
fn a_cited_block_ends_its_row_with_the_count() {
    let (mut app, _dir) = graph();
    let screen = paint(&mut app);
    assert!(
        screen.contains("the block everyone cites 3"),
        "no count on the cited row: {screen}"
    );
}

#[test]
fn a_block_nobody_cites_draws_no_count() {
    let (mut app, _dir) = graph();
    let screen = paint(&mut app);
    let row = screen
        .lines()
        .find(|l| l.contains("nobody cites me"))
        .expect("the row is drawn");
    let after = row.split("nobody cites me").nth(1).unwrap();
    assert!(
        !after.trim_start().starts_with(|c: char| c.is_ascii_digit()),
        "an uncited block drew a count: {row}"
    );
}

#[test]
fn nothing_is_drawn_while_the_index_is_still_building() {
    let (mut app, _dir) = graph();
    let (_tx, rx) = std::sync::mpsc::channel();
    app.index_rx = Some(rx);
    let screen = paint(&mut app);
    assert!(
        !screen.contains("the block everyone cites 3"),
        "a count was drawn from an index that is not finished: {screen}"
    );
    press(&mut app, 'g');
    press(&mut app, 'b');
    assert!(app.overlay.is_none(), "the list opened on a pending index");
}

#[test]
fn a_long_cited_row_keeps_its_count_on_the_last_wrapped_row() {
    let (mut app, _dir) = graph();
    let long = "word ".repeat(40);
    app.page.blocks[0].text = long.trim_end().to_string();
    let screen = paint(&mut app);
    let last = screen
        .lines()
        .rfind(|l| l.contains("word"))
        .expect("the block is drawn");
    assert!(
        last.contains("word 3"),
        "the count is not on the last wrapped row: {screen}"
    );
}
