//! In-block selection in Insert mode: `Shift+←/→/Home/End` extend it,
//! typing and deleting replace it, a plain arrow collapses it.

use super::handle_insert_key;
use crate::actions::block::InsertCursor;
use crate::state::{App, Mode};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use outl_core::{ActorId, Workspace};
use tempfile::TempDir;

fn app_with_blocks(texts: &[&str], selected: usize, cursor_col: usize) -> (App, TempDir) {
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
    for text in texts {
        app.page.blocks.push(outl_md::parse::OutlineNode {
            text: text.to_string(),
            children: vec![],
            properties: vec![],
        });
    }
    app.flat_len = texts.len();
    app.selected = selected;
    app.cursor_col = cursor_col;
    app.enter_insert(InsertCursor::AtCursor);
    (app, dir)
}

/// "ship it" with the caret parked at the end.
fn app_editing_a_block() -> (App, TempDir) {
    app_with_blocks(&["ship it"], 0, "ship it".chars().count())
}

fn key(app: &mut App, code: KeyCode, mods: KeyModifiers) {
    handle_insert_key(app, KeyEvent::new(code, mods)).unwrap();
}

fn shift(app: &mut App, code: KeyCode) {
    key(app, code, KeyModifiers::SHIFT);
}

fn press(app: &mut App, code: KeyCode) {
    key(app, code, KeyModifiers::NONE);
}

fn buffer(app: &App) -> &crate::edit_buffer::EditBuffer {
    match &app.mode {
        Mode::Insert { buffer, .. } => buffer,
        other => panic!("expected Insert mode, got {other:?}"),
    }
}

#[test]
fn shift_left_selects_the_char_before_the_caret() {
    let (mut app, _d) = app_editing_a_block();
    shift(&mut app, KeyCode::Left);
    shift(&mut app, KeyCode::Left);
    assert_eq!(buffer(&app).selection(), Some(5..7));
    assert_eq!(buffer(&app).selected_text().as_deref(), Some("it"));
}

#[test]
fn shift_right_extends_forward_and_shift_home_end_reach_the_line_edges() {
    let (mut app, _d) = app_with_blocks(&["ship it"], 0, 2);
    shift(&mut app, KeyCode::Right);
    assert_eq!(buffer(&app).selection(), Some(2..3));
    shift(&mut app, KeyCode::End);
    assert_eq!(buffer(&app).selection(), Some(2..7));
    press(&mut app, KeyCode::Left);
    shift(&mut app, KeyCode::Home);
    assert_eq!(buffer(&app).selection(), Some(0..2));
}

#[test]
fn typing_over_a_selection_replaces_it() {
    let (mut app, _d) = app_editing_a_block();
    shift(&mut app, KeyCode::Left);
    shift(&mut app, KeyCode::Left);
    key(&mut app, KeyCode::Char('X'), KeyModifiers::SHIFT);
    assert_eq!(buffer(&app).as_string(), "ship X");
    assert_eq!(buffer(&app).selection(), None);
}

#[test]
fn a_delimiter_wraps_the_selection_instead_of_replacing_it() {
    for (ch, expected) in [
        ('*', "**ship it**"),
        ('_', "__ship it__"),
        ('~', "~~ship it~~"),
        ('`', "``ship it``"),
        ('[', "[[ship it]]"),
    ] {
        let (mut app, _d) = app_editing_a_block();
        shift(&mut app, KeyCode::Home);
        press(&mut app, KeyCode::Char(ch));
        press(&mut app, KeyCode::Char(ch));
        assert_eq!(buffer(&app).as_string(), expected);
        assert_eq!(buffer(&app).selected_text().as_deref(), Some("ship it"));
        assert!(app.autocomplete.is_none(), "{ch:?} opened a popup");
    }
}

#[test]
fn backspace_and_delete_remove_the_selection_only() {
    let (mut app, _d) = app_editing_a_block();
    shift(&mut app, KeyCode::Left);
    shift(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Backspace);
    assert_eq!(buffer(&app).as_string(), "ship ");

    let (mut app, _d) = app_with_blocks(&["ship it"], 0, 0);
    shift(&mut app, KeyCode::Right);
    shift(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Delete);
    assert_eq!(buffer(&app).as_string(), "ip it");
}

#[test]
fn a_soft_newline_replaces_the_selection() {
    let (mut app, _d) = app_editing_a_block();
    shift(&mut app, KeyCode::Left);
    shift(&mut app, KeyCode::Left);
    key(&mut app, KeyCode::Enter, KeyModifiers::ALT);
    assert_eq!(buffer(&app).as_string(), "ship \n");

    let (mut app, _d) = app_editing_a_block();
    shift(&mut app, KeyCode::Left);
    key(&mut app, KeyCode::Enter, KeyModifiers::SHIFT);
    assert_eq!(buffer(&app).as_string(), "ship i\n");
}

#[test]
fn a_plain_arrow_collapses_the_selection_to_its_edge() {
    let (mut app, _d) = app_editing_a_block();
    shift(&mut app, KeyCode::Left);
    shift(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Left);
    assert_eq!(buffer(&app).selection(), None);
    assert_eq!(buffer(&app).cursor, 5, "← collapses to the selection start");

    shift(&mut app, KeyCode::Right);
    shift(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    assert_eq!(buffer(&app).selection(), None);
    assert_eq!(buffer(&app).cursor, 7, "→ collapses to the selection end");
}

#[test]
fn plain_home_and_end_clear_the_selection() {
    let (mut app, _d) = app_editing_a_block();
    shift(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Home);
    assert_eq!(buffer(&app).selection(), None);
    assert_eq!(buffer(&app).cursor, 0);
}

#[test]
fn shift_left_at_the_start_does_not_change_block() {
    let (mut app, _d) = app_with_blocks(&["first", "second"], 1, 0);
    shift(&mut app, KeyCode::Left);
    assert_eq!(
        app.selected, 1,
        "Shift never spills into the previous block"
    );
    assert_eq!(buffer(&app).selection(), None);
}

#[test]
fn shift_right_at_the_end_does_not_change_block() {
    let (mut app, _d) = app_with_blocks(&["first", "second"], 0, 5);
    shift(&mut app, KeyCode::Right);
    assert_eq!(app.selected, 0, "Shift never spills into the next block");
    assert_eq!(buffer(&app).selection(), None);
}

#[test]
fn a_selection_ending_at_the_block_edge_collapses_instead_of_spilling() {
    let (mut app, _d) = app_with_blocks(&["first", "second"], 1, 3);
    shift(&mut app, KeyCode::Left);
    shift(&mut app, KeyCode::Left);
    shift(&mut app, KeyCode::Left);
    assert_eq!(buffer(&app).cursor, 0);
    press(&mut app, KeyCode::Left);
    assert_eq!(
        app.selected, 1,
        "the arrow collapsed the selection, it did not walk"
    );
    assert_eq!(buffer(&app).selection(), None);
}

#[test]
fn shift_up_and_down_keep_the_selection_and_the_block() {
    let (mut app, _d) = app_with_blocks(&["above", "ship it", "below"], 1, 7);
    shift(&mut app, KeyCode::Left);
    shift(&mut app, KeyCode::Left);
    for code in [KeyCode::Up, KeyCode::Down] {
        shift(&mut app, code);
        assert_eq!(app.selected, 1, "{code:?} left the block");
        assert_eq!(buffer(&app).selection(), Some(5..7), "{code:?} dropped it");
    }
}

#[test]
fn plain_enter_replaces_the_selection_before_splitting() {
    let (mut app, _d) = app_editing_a_block();
    shift(&mut app, KeyCode::Left);
    shift(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.page.blocks[0].text, "ship ");
    assert_eq!(buffer(&app).as_string(), "");
}

/// A live selection must not eat the trigger's characters: the first
/// `delete_back` would remove the selection instead of one `[`.
#[test]
fn accepting_an_autocomplete_with_a_selection_keeps_the_trigger_intact() {
    use crate::state::{AutocompleteKind, AutocompleteState};

    let (mut app, _d) = app_with_blocks(&["see [[foo"], 0, 9);
    if let Mode::Insert { buffer, .. } = &mut app.mode {
        buffer.cursor = 6;
        buffer.anchor = Some(9);
    }
    app.autocomplete = Some(AutocompleteState {
        kind: AutocompleteKind::PageRef,
        query: String::new(),
        candidates: vec!["Choice".to_string()],
        selected: 0,
    });
    app.accept_autocomplete();
    assert_eq!(buffer(&app).as_string(), "see [[Choice]]foo");
}
