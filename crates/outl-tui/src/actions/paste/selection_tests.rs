//! Paste over an in-block selection in Insert mode.

use crate::actions::block::InsertCursor;
use crate::state::{App, Mode};
use outl_core::{ActorId, Workspace};
use tempfile::TempDir;

/// Insert mode on "see docs here", caret after "docs" (col 8).
fn app_editing() -> (App, TempDir) {
    app_editing_text("see docs here", 8)
}

fn app_editing_text(block: &str, col: usize) -> (App, TempDir) {
    let dir = TempDir::new().unwrap();
    let actor = ActorId::new();
    let ws = Workspace::open_in_memory(actor).unwrap();
    let mut app = App::new_for_tests(
        dir.path().to_path_buf(),
        ws,
        actor,
        crate::theme::default_theme(),
        false,
    )
    .unwrap();
    app.page.blocks.clear();
    app.page.blocks.push(outl_md::parse::OutlineNode {
        text: block.into(),
        children: vec![],
        properties: vec![],
    });
    app.flat_len = 1;
    app.selected = 0;
    app.cursor_col = col;
    app.enter_insert(InsertCursor::AtCursor);
    (app, dir)
}

fn select_left(app: &mut App, n: usize) {
    if let Mode::Insert { buffer, .. } = &mut app.mode {
        for _ in 0..n {
            buffer.extend_left();
        }
    }
}

fn text(app: &App) -> String {
    match &app.mode {
        Mode::Insert { buffer, .. } => buffer.as_string(),
        other => panic!("expected Insert mode, got {other:?}"),
    }
}

#[test]
fn a_url_over_a_selection_becomes_a_link() {
    let (mut app, _d) = app_editing();
    select_left(&mut app, 4);
    app.paste_external("https://x.io".into());
    assert_eq!(text(&app), "see [docs](https://x.io) here");
    assert_eq!(app.status, "pasted link");
}

#[test]
fn plain_text_over_a_selection_replaces_it() {
    let (mut app, _d) = app_editing();
    select_left(&mut app, 4);
    app.paste_external("words".into());
    assert_eq!(text(&app), "see words here");
    assert_eq!(app.status, "pasted text");
}

#[test]
fn a_url_without_a_selection_is_inserted_raw() {
    let (mut app, _d) = app_editing();
    app.paste_external("https://x.io".into());
    assert_eq!(text(&app), "see docshttps://x.io here");
}

#[test]
fn a_selection_that_cannot_take_a_link_is_replaced_by_the_url() {
    // "#docs" would turn into a tag inside a link label, so no link.
    let (mut app, _d) = app_editing_text("see #docs here", 9);
    select_left(&mut app, 5);
    app.paste_external("https://x.io".into());
    assert_eq!(text(&app), "see https://x.io here");
    assert_eq!(app.status, "pasted text");
}
