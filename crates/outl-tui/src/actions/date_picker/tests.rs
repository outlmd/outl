//! What the `/date` picker has to get right.
//!
//! Driven through the same entry points the event loop uses
//! (`handle_insert_key` for the slash accept, `handle_overlay_key`
//! while the picker owns the keyboard), so a wiring regression fails
//! here rather than only in a terminal.

use super::*;

use crate::actions::block::InsertCursor;
use crate::input::{handle_insert_key, handle_overlay_key};
use crate::state::AutocompleteKind;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use outl_actions::dates::journal_ref;
use outl_core::{ActorId, Workspace};
use tempfile::TempDir;

/// "ship it" in Insert, the caret parked after "ship " (char 5).
fn app_editing_mid_text() -> (App, TempDir) {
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
        text: "ship it".to_string(),
        children: vec![],
        properties: vec![],
    });
    app.flat_len = 1;
    app.selected = 0;
    app.cursor_col = 5;
    app.enter_insert(InsertCursor::AtCursor);
    (app, dir)
}

fn press(app: &mut App, code: KeyCode) {
    handle_overlay_key(app, KeyEvent::new(code, KeyModifiers::NONE)).unwrap();
}

fn press_shift(app: &mut App, c: char) {
    handle_overlay_key(app, KeyEvent::new(KeyCode::Char(c), KeyModifiers::SHIFT)).unwrap();
}

fn buffer_and_caret(app: &App) -> (String, usize) {
    match &app.mode {
        Mode::Insert { buffer, .. } => (buffer.as_string(), buffer.cursor),
        other => panic!("expected Insert mode, got {other:?}"),
    }
}

fn picker(app: &App) -> &DatePickerState {
    match &app.overlay {
        Some(Overlay::DatePicker(p)) => p,
        other => panic!("expected the date picker, got {other:?}"),
    }
}

/// Type `/date` in the block and accept the `date` row, the way a user
/// does: through the Insert key handler and the inline slash popup.
fn accept_slash_date(app: &mut App) {
    for c in "/date".chars() {
        handle_insert_key(app, KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)).unwrap();
    }
    let ac = app
        .autocomplete
        .as_mut()
        .expect("typing /date opens the slash popup");
    assert!(matches!(ac.kind, AutocompleteKind::SlashCommand));
    ac.selected = ac
        .candidates
        .iter()
        .position(|c| c == "date")
        .expect("`date` is offered in the slash popup now that it has a picker");
    handle_insert_key(app, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)).unwrap();
}

#[test]
fn the_inline_slash_opens_the_picker_with_the_token_removed_and_insert_kept() {
    let (mut app, _d) = app_editing_mid_text();
    accept_slash_date(&mut app);

    let state = picker(&app);
    assert_eq!(state.cursor, state.today, "the picker opens on today");
    assert_eq!(state.command, "date");
    assert_eq!(
        buffer_and_caret(&app),
        ("ship it".to_string(), 5),
        "the `/date` token is gone and the caret is back where it was typed"
    );
    assert!(app.autocomplete.is_none());
}

#[test]
fn enter_inserts_the_picked_day_mid_text_with_the_caret_after_the_link() {
    let (mut app, _d) = app_editing_mid_text();
    accept_slash_date(&mut app);
    let tomorrow = picker(&app).today + chrono::Duration::days(1);

    press(&mut app, KeyCode::Char('l'));
    press(&mut app, KeyCode::Enter);

    let link = journal_ref(tomorrow);
    let (text, caret) = buffer_and_caret(&app);
    assert_eq!(text, format!("ship {link}it"));
    assert_eq!(caret, 5 + link.chars().count());
    assert!(app.overlay.is_none(), "accept closes the picker");
}

#[test]
fn esc_closes_the_picker_and_keeps_editing_without_the_token() {
    let (mut app, _d) = app_editing_mid_text();
    accept_slash_date(&mut app);

    press(&mut app, KeyCode::Esc);

    assert!(app.overlay.is_none());
    assert_eq!(buffer_and_caret(&app), ("ship it".to_string(), 5));
}

#[test]
fn q_also_closes_the_picker() {
    let (mut app, _d) = app_editing_mid_text();
    accept_slash_date(&mut app);
    press(&mut app, KeyCode::Char('q'));
    assert!(app.overlay.is_none());
    assert!(matches!(app.mode, Mode::Insert { .. }));
}

#[test]
fn an_empty_date_outside_insert_opens_nothing_and_teaches_the_typed_forms() {
    let (mut app, _d) = app_editing_mid_text();
    app.commit_insert();
    assert!(matches!(app.mode, Mode::Normal));

    let registry = app.command_registry.clone();
    registry.dispatch(&mut app, "date").unwrap();

    assert!(app.overlay.is_none(), "no picker without a caret to fill");
    // `:date` from Normal is what reaches this, so the reply is the
    // catalog's usage line, never a sentence about a `/date` nobody typed.
    assert!(
        app.status.contains(outl_actions::insert::DATE_USAGE),
        "got {:?}",
        app.status
    );
}

#[test]
fn every_key_in_the_table_moves_the_cursor_through_the_shared_step() {
    let (mut app, _d) = app_editing_mid_text();
    accept_slash_date(&mut app);
    let today = picker(&app).today;
    let from = |app: &mut App, d: NaiveDate| {
        if let Some(Overlay::DatePicker(p)) = app.overlay.as_mut() {
            p.cursor = d;
        }
    };
    let start = NaiveDate::from_ymd_opt(2026, 6, 15).unwrap();
    let cases: Vec<(KeyEvent, NaiveDate)> = vec![
        (key('l'), start + chrono::Duration::days(1)),
        (code(KeyCode::Right), start + chrono::Duration::days(1)),
        (key('h'), start - chrono::Duration::days(1)),
        (code(KeyCode::Left), start - chrono::Duration::days(1)),
        (key('j'), start + chrono::Duration::days(7)),
        (code(KeyCode::Down), start + chrono::Duration::days(7)),
        (key('k'), start - chrono::Duration::days(7)),
        (code(KeyCode::Up), start - chrono::Duration::days(7)),
        (shift('L'), NaiveDate::from_ymd_opt(2026, 7, 15).unwrap()),
        (
            code(KeyCode::PageDown),
            NaiveDate::from_ymd_opt(2026, 7, 15).unwrap(),
        ),
        (shift('H'), NaiveDate::from_ymd_opt(2026, 5, 15).unwrap()),
        (
            code(KeyCode::PageUp),
            NaiveDate::from_ymd_opt(2026, 5, 15).unwrap(),
        ),
        (key('t'), today),
    ];
    for (event, want) in cases {
        from(&mut app, start);
        handle_overlay_key(&mut app, event).unwrap();
        assert_eq!(picker(&app).cursor, want, "after {event:?}");
    }
}

fn key(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
}

fn shift(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::SHIFT)
}

fn code(c: KeyCode) -> KeyEvent {
    KeyEvent::new(c, KeyModifiers::NONE)
}

/// January 31st plus a month is February's last day, not March 3rd —
/// the clamp the picker inherits from `outl_actions::date_picker::step`.
#[test]
fn a_month_step_clamps_the_day_to_the_target_months_last_day() {
    let (mut app, _d) = app_editing_mid_text();
    accept_slash_date(&mut app);
    if let Some(Overlay::DatePicker(p)) = app.overlay.as_mut() {
        p.cursor = NaiveDate::from_ymd_opt(2026, 1, 31).unwrap();
    }
    press_shift(&mut app, 'L');
    assert_eq!(
        picker(&app).cursor,
        NaiveDate::from_ymd_opt(2026, 2, 28).unwrap()
    );
}

/// A Ctrl chord is not a picker key: `Ctrl+L` must not move the cursor
/// a day, the same allowlist `is_typed_text` applies to the buffer.
#[test]
fn a_ctrl_chord_does_not_move_the_cursor() {
    let (mut app, _d) = app_editing_mid_text();
    accept_slash_date(&mut app);
    let before = picker(&app).cursor;
    handle_overlay_key(
        &mut app,
        KeyEvent::new(KeyCode::Char('l'), KeyModifiers::CONTROL),
    )
    .unwrap();
    assert_eq!(picker(&app).cursor, before);
}

#[test]
fn a_sunday_week_start_reaches_the_picker_and_its_grid() {
    let (mut app, _d) = app_editing_mid_text();
    app.calendar_week_start = outl_config::WeekStart::Sunday;
    accept_slash_date(&mut app);
    if let Some(Overlay::DatePicker(p)) = app.overlay.as_mut() {
        // November 2026 starts on a Sunday, so a Sunday-first grid has
        // the 1st in the first cell and a Monday-first one does not.
        p.cursor = NaiveDate::from_ymd_opt(2026, 11, 18).unwrap();
    }
    let state = picker(&app);
    assert_eq!(state.week_start, chrono::Weekday::Sun);

    let lines: Vec<String> = crate::view::date_picker::lines(&app, state)
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .collect();
    assert!(
        lines.iter().any(|l| l.trim_start().starts_with("Su Mo Tu")),
        "header starts on Sunday: {lines:#?}"
    );
    let first_week = lines
        .iter()
        .find(|l| l.contains(" 1"))
        .expect("a row holds the 1st");
    assert!(
        first_week.trim_start().starts_with("1 "),
        "the 1st is the first cell of a Sunday-first November 2026: {first_week:?}"
    );
}

#[test]
fn colon_hands_off_to_the_typed_command_line() {
    let (mut app, _d) = app_editing_mid_text();
    accept_slash_date(&mut app);

    press(&mut app, KeyCode::Char(':'));

    match &app.overlay {
        Some(Overlay::Command(c)) => assert_eq!(c.buffer.as_string(), "date "),
        other => panic!("expected the command line, got {other:?}"),
    }
    assert!(matches!(app.mode, Mode::Insert { .. }));

    // And the offset form still writes into the same caret.
    let registry = app.command_registry.clone();
    app.overlay = None;
    registry.dispatch(&mut app, "date 2026-12-08").unwrap();
    assert_eq!(buffer_and_caret(&app).0, "ship [[2026-12-08]]it");
}

/// `Ctrl+S` commits Insert underneath an open overlay (the event loop
/// handles it before the overlay router). An accept after that has no
/// caret to write into: it must say so and insert nothing, never
/// re-open the block or write into a stale buffer.
#[test]
fn accept_after_insert_was_committed_inserts_nothing() {
    let (mut app, _d) = app_editing_mid_text();
    accept_slash_date(&mut app);
    app.commit_insert();
    assert!(matches!(app.mode, Mode::Normal));
    let before = app.page.blocks[0].text.clone();

    press(&mut app, KeyCode::Enter);

    assert!(app.overlay.is_none(), "the picker closes");
    assert!(matches!(app.mode, Mode::Normal));
    assert_eq!(app.page.blocks[0].text, before, "nothing was inserted");
    assert!(
        app.status.contains("nothing inserted"),
        "got {:?}",
        app.status
    );
}
