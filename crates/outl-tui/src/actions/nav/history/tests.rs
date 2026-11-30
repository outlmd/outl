use super::*;
use crate::actions::page_test_support::{fresh_app, press, seed};
use crate::state::View;
use chrono::NaiveDate;

fn is_today(app: &App) -> bool {
    app.view == View::Journal(outl_actions::clock::today())
}

fn is_page(app: &App, slug: &str) -> bool {
    matches!(&app.view, View::Page(p) if p.file_stem().and_then(|s| s.to_str()) == Some(slug))
}

/// What the event loop does between events.
fn tick(app: &mut App) {
    app.observe_navigation();
}

#[test]
fn back_and_forward_walk_today_zoom_tag() {
    let (mut app, _dir) = fresh_app();
    seed(&mut app);
    app.go_today().unwrap();
    tick(&mut app);

    press(&mut app, 'z');
    press(&mut app, 'i');
    assert_eq!(app.zoom_stack, vec![vec![0]]);
    tick(&mut app);

    app.open_page_by_name("alpha").unwrap();
    tick(&mut app);
    assert!(is_page(&app, "alpha"));

    // On a page: history.
    press(&mut app, '[');
    assert!(is_today(&app));
    assert_eq!(app.zoom_stack, vec![vec![0]], "the zoom comes back with it");
    tick(&mut app);

    // Zoomed, even inside a journal: still history.
    press(&mut app, '[');
    assert!(is_today(&app));
    assert!(app.zoom_stack.is_empty());
    tick(&mut app);

    // On a journal with no zoom: days, not forward to the zoom.
    let today = outl_actions::clock::today();
    press(&mut app, ']');
    assert_eq!(
        app.view,
        View::Journal(outl_actions::dates::next_journal_date(today))
    );
    tick(&mut app);
    press(&mut app, '[');
    assert!(is_today(&app));
}

#[test]
fn brackets_step_days_on_a_journal_with_no_zoom() {
    let (mut app, _dir) = fresh_app();
    let day = |d| View::Journal(NaiveDate::from_ymd_opt(2020, 3, d).unwrap());
    app.open_journal(NaiveDate::from_ymd_opt(2020, 3, 10).unwrap())
        .unwrap();
    tick(&mut app);

    press(&mut app, '[');
    assert_eq!(app.view, day(9), "steps the open day, never today");
    tick(&mut app);
    press(&mut app, ']');
    press(&mut app, ']');
    assert_eq!(app.view, day(11));
    tick(&mut app);

    // A day step is a navigation: a page opened from here comes back
    // to the day it was opened from.
    app.open_page_by_name("alpha").unwrap();
    tick(&mut app);
    press(&mut app, '[');
    assert_eq!(app.view, day(11));
}

#[test]
fn g_bracket_steps_the_open_journal_not_today() {
    let (mut app, _dir) = fresh_app();
    app.view = View::Journal(NaiveDate::from_ymd_opt(2020, 3, 10).unwrap());
    press(&mut app, 'g');
    press(&mut app, '[');
    assert_eq!(
        app.view,
        View::Journal(NaiveDate::from_ymd_opt(2020, 3, 9).unwrap())
    );
    press(&mut app, 'g');
    press(&mut app, ']');
    press(&mut app, 'g');
    press(&mut app, ']');
    assert_eq!(
        app.view,
        View::Journal(NaiveDate::from_ymd_opt(2020, 3, 11).unwrap())
    );
}

#[test]
fn a_reload_of_the_same_location_records_nothing() {
    let (mut app, _dir) = fresh_app();
    app.go_today().unwrap();
    tick(&mut app);
    app.load_current();
    tick(&mut app);
    assert!(!app.nav.history.can_back());
}

#[test]
fn back_with_nothing_behind_says_so() {
    let (mut app, _dir) = fresh_app();
    app.open_page_by_name("alpha").unwrap();
    tick(&mut app);
    press(&mut app, '[');
    assert!(is_page(&app, "alpha"));
    assert!(app.status.contains("nothing to go back"));
}

#[test]
fn back_skips_a_deleted_page_and_does_not_recreate_it() {
    let (mut app, _dir) = fresh_app();
    seed(&mut app);
    app.go_today().unwrap();
    tick(&mut app);
    app.open_page_by_name("alpha").unwrap();
    tick(&mut app);
    // Back is pressed from a page: on today it would step a day.
    app.open_page_by_name("beta").unwrap();
    tick(&mut app);

    let alpha = app.workspace_root.join("pages/alpha.md");
    std::fs::remove_file(&alpha).unwrap();

    press(&mut app, '[');
    assert!(is_today(&app), "alpha was dropped, today is what is left");
    assert!(!alpha.exists(), "back must never create a page");
}

#[test]
fn a_new_navigation_clears_forward() {
    let (mut app, _dir) = fresh_app();
    seed(&mut app);
    app.go_today().unwrap();
    tick(&mut app);
    app.open_page_by_name("alpha").unwrap();
    tick(&mut app);

    press(&mut app, '[');
    assert!(app.nav.history.can_forward());
    tick(&mut app);

    app.open_page_by_name("beta").unwrap();
    tick(&mut app);
    assert!(!app.nav.history.can_forward());
}
