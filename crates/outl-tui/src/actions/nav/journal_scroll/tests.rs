//! `j` / `k` past a journal day's edge. Dates are offsets from the real
//! `clock::today()`, because the neighbour search stops at today.

use super::TEST_ENABLED;
use crate::state::{App, Mode, View};
use chrono::{Duration, NaiveDate};
use outl_actions::clock;
use outl_core::hlc::HlcGenerator;
use outl_core::{ActorId, Workspace};
use outl_md::reconcile::reconcile_md;
use std::path::Path;
use tempfile::TempDir;

fn day(offset_back: i64) -> NaiveDate {
    clock::today() - Duration::days(offset_back)
}

/// An app on `start`, whose workspace holds one journal per `(days back,
/// block texts)` entry. Days not listed have no page at all.
fn app_with_days(days: &[(i64, &[&str])], start: i64) -> (App, TempDir) {
    TEST_ENABLED.with(|e| e.set(true));
    let dir = TempDir::new().unwrap();
    let actor = ActorId::new();
    let mut ws = Workspace::open_in_memory(actor).unwrap();
    let hlc = HlcGenerator::new(actor);
    std::fs::create_dir_all(dir.path().join("journals")).unwrap();
    for (back, texts) in days {
        let path = dir
            .path()
            .join("journals")
            .join(format!("{}.md", day(*back).format("%Y-%m-%d")));
        let body: String = texts.iter().map(|t| format!("- {t}\n")).collect();
        std::fs::write(&path, body).unwrap();
        reconcile_md(&mut ws, &hlc, &path, None).unwrap();
    }
    let mut app = App::new_for_tests(
        dir.path().to_path_buf(),
        ws,
        actor,
        crate::theme::default_theme(),
        false,
    )
    .unwrap();
    app.view = View::Journal(day(start));
    app.load_current_no_autorun();
    (app, dir)
}

fn journal_files(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root.join("journals"))
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn at_last_block(app: &mut App) {
    app.selected = app.flat_len - 1;
}

#[test]
fn j_past_last_block_crosses_to_previous_day_with_content() {
    let (mut app, _d) = app_with_days(&[(0, &["a", "b"]), (3, &["old"])], 0);
    app.move_selection(1);
    assert_eq!(app.view, View::Journal(day(0)), "inside the day, no cross");
    assert_eq!(app.selected, 1);

    app.move_selection(1);
    assert_eq!(app.view, View::Journal(day(3)), "skips the two empty days");
    assert_eq!(app.selected, 0);
    assert_eq!(app.page.blocks[0].text, "old");
    assert_eq!(app.status, day(3).format("%a %-d %b").to_string());
}

#[test]
fn j_with_nothing_older_stays_put() {
    let (mut app, _d) = app_with_days(&[(0, &["only"])], 0);
    app.move_selection(1);
    assert_eq!(app.view, View::Journal(day(0)));
    assert_eq!(app.selected, 0);
}

#[test]
fn k_past_first_block_crosses_to_newer_day_until_today() {
    let (mut app, _d) = app_with_days(&[(0, &["t"]), (2, &["mid1", "mid2"]), (5, &["old"])], 5);
    app.move_selection(-1);
    assert_eq!(app.view, View::Journal(day(2)));
    assert_eq!(app.selected, 1, "walking up lands on the bottom of the day");

    app.selected = 0;
    app.move_selection(-1);
    assert_eq!(app.view, View::Journal(day(0)));

    app.move_selection(-1);
    assert_eq!(app.view, View::Journal(day(0)), "never past today");
}

#[test]
fn crossing_never_creates_a_journal_file() {
    let (mut app, d) = app_with_days(&[(0, &["a"]), (4, &["old"])], 0);
    let before = journal_files(d.path());
    app.move_selection(1);
    assert_eq!(app.view, View::Journal(day(4)));
    let created: Vec<_> = journal_files(d.path())
        .into_iter()
        .filter(|f| !before.contains(f))
        .collect();
    let skipped: Vec<String> = (1..4)
        .map(|b| format!("{}.md", day(b).format("%Y-%m-%d")))
        .collect();
    assert!(
        created.iter().all(|f| !skipped.contains(f)),
        "a day with nothing written got a file: {created:?}"
    );
}

#[test]
fn crossing_does_not_run_auto_run_blocks() {
    let query = "```query\ntag: nothing\n```";
    let (mut app, _d) = app_with_days(&[(0, &["a"]), (2, &[query])], 0);

    // Control: the same page opened the normal way does auto-run.
    app.view = View::Journal(day(2));
    app.load_current();
    assert!(
        app.status.starts_with("auto-ran"),
        "the control must auto-run, or this test proves nothing: {:?}",
        app.status
    );

    app.view = View::Journal(day(0));
    app.load_current_no_autorun();
    app.status.clear();
    app.move_selection(1);
    assert_eq!(app.view, View::Journal(day(2)));
    assert!(
        !app.status.starts_with("auto-ran"),
        "crossing ran a block: {:?}",
        app.status
    );
}

#[test]
fn insert_visual_and_zoom_never_cross() {
    let (mut app, _d) = app_with_days(&[(0, &["a", "b"]), (3, &["old"])], 0);
    at_last_block(&mut app);

    app.mode = Mode::Visual { anchor: 0 };
    app.move_selection(1);
    assert_eq!(app.view, View::Journal(day(0)), "Visual");

    app.mode = Mode::Normal;
    app.enter_insert(crate::actions::block::InsertCursor::AtCursor);
    assert!(matches!(app.mode, Mode::Insert { .. }), "setup");
    app.move_selection(1);
    assert_eq!(app.view, View::Journal(day(0)), "Insert");

    app.mode = Mode::Normal;
    app.zoom_stack = vec![vec![0]];
    app.move_selection(1);
    app.move_selection(-1);
    assert_eq!(app.view, View::Journal(day(0)), "zoomed");
}

#[test]
fn ctrl_d_never_crosses() {
    let (mut app, _d) = app_with_days(&[(0, &["a", "b"]), (3, &["old"])], 0);
    at_last_block(&mut app);
    app.viewport_height = 20;
    app.move_selection((app.viewport_height.max(2) / 2) as i32);
    app.move_selection(app.viewport_height as i32);
    app.move_selection(i32::MAX / 2);
    assert_eq!(app.view, View::Journal(day(0)));

    app.selected = 0;
    app.move_selection(-((app.viewport_height.max(2) / 2) as i32));
    app.move_selection(i32::MIN / 2);
    assert_eq!(app.view, View::Journal(day(0)));
}

#[test]
fn a_page_never_crosses() {
    let (mut app, d) = app_with_days(&[(0, &["a"]), (3, &["old"])], 0);
    let page = d.path().join("pages").join("p.md");
    std::fs::create_dir_all(page.parent().unwrap()).unwrap();
    std::fs::write(&page, "- p\n").unwrap();
    app.view = View::Page(page.clone());
    app.load_current_no_autorun();
    app.move_selection(1);
    assert_eq!(app.view, View::Page(page));
}

#[test]
fn config_off_restores_the_old_stop() {
    let (mut app, _d) = app_with_days(&[(0, &["a"]), (3, &["old"])], 0);
    TEST_ENABLED.with(|e| e.set(false));
    app.move_selection(1);
    assert_eq!(app.view, View::Journal(day(0)));
    assert_eq!(app.selected, 0);
}

#[test]
fn k_walks_back_to_an_empty_today() {
    let (mut app, _d) = app_with_days(&[(3, &["yesterday-ish"])], 3);
    app.move_selection(-1);
    assert_eq!(app.view, View::Journal(day(0)), "today is always reachable");
}

#[test]
fn backspace_on_an_empty_first_block_stays_on_its_day() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let (mut app, _d) = app_with_days(&[(0, &["t"]), (3, &["a"])], 3);
    app.selected = 0;
    app.create_block_above();
    assert!(matches!(app.mode, Mode::Insert { .. }));
    crate::input::handle_insert_key(
        &mut app,
        KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE),
    )
    .unwrap();
    assert_eq!(app.view, View::Journal(day(3)), "the delete must not cross");
}

#[test]
fn the_wheel_never_crosses_a_day() {
    use crossterm::event::{KeyModifiers, MouseEvent, MouseEventKind};
    let (mut app, _d) = app_with_days(&[(0, &["t"]), (3, &["a"])], 3);
    for kind in [MouseEventKind::ScrollUp, MouseEventKind::ScrollDown] {
        app.handle_mouse(MouseEvent {
            kind,
            column: 1,
            row: 1,
            modifiers: KeyModifiers::NONE,
        });
    }
    assert_eq!(app.view, View::Journal(day(3)));
}

#[test]
fn k_lands_on_the_last_backlink_row_so_j_is_its_inverse() {
    use crate::state::Focus;
    let slug1 = day(1).format("%Y-%m-%d").to_string();
    let cite = format!("cites [[{slug1}]]");
    let (mut app, d) = app_with_days(&[(0, &[cite.as_str()]), (1, &["mid"]), (2, &["old"])], 2);
    let metas: Vec<_> = [0, 1, 2]
        .iter()
        .filter_map(|b| {
            outl_actions::find_by_slug(&app.workspace, &day(*b).format("%Y-%m-%d").to_string())
        })
        .filter_map(|id| outl_actions::page_meta(&app.workspace, id))
        .collect();
    *app.backlink_index.borrow_mut() = Some(outl_actions::build_backlink_index_from_disk(
        &metas,
        d.path(),
    ));
    app.show_backlinks = true;
    app.move_selection(-1);
    assert_eq!(app.view, View::Journal(day(1)));
    assert!(
        matches!(app.focus, Focus::Backlink { .. }),
        "k landed on the outline, not the day's last navigable row: {:?}",
        app.focus
    );
    app.move_selection(1);
    assert_eq!(
        app.view,
        View::Journal(day(2)),
        "j from that row returns to where k started"
    );
}
