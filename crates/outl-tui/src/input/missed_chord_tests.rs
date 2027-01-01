//! Regression tests for incomplete Normal-mode chords ([#433]).
//!
//! A chord arm that missed its second key used to fall through to the
//! bare-key `match`; the second key is swallowed and the status hint clears.

use super::normal::handle_normal_key;
use crate::state::{App, View};
use chrono::NaiveDate;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use outl_core::id::ActorId;
use outl_core::workspace::Workspace;
use tempfile::TempDir;

fn test_app() -> (App, TempDir) {
    let dir = TempDir::new().unwrap();
    let actor = ActorId::new();
    let ws = Workspace::open_in_memory(actor).unwrap();
    let app = App::new_for_tests(
        dir.path().to_path_buf(),
        ws,
        actor,
        crate::theme::default_theme(),
        false,
    )
    .unwrap();
    (app, dir)
}

fn press(app: &mut App, code: KeyCode) {
    handle_normal_key(app, KeyEvent::new(code, KeyModifiers::NONE)).unwrap();
}

#[test]
fn a_missed_g_chord_does_not_dispatch_the_second_key() {
    let (mut app, _dir) = test_app();
    let stuck = View::Journal(NaiveDate::from_ymd_opt(2020, 3, 10).unwrap());
    app.view = stuck.clone();

    press(&mut app, KeyCode::Char('g'));
    assert_eq!(app.pending_chord, Some('g'));

    press(&mut app, KeyCode::Char('t'));

    assert_eq!(
        app.view, stuck,
        "`g` then `t` must not fall through to the bare `t` binding (go today)"
    );
    assert!(app.pending_chord.is_none());
}

#[test]
fn a_missed_z_chord_does_not_arm_replace() {
    let (mut app, _dir) = test_app();

    press(&mut app, KeyCode::Char('z'));
    assert_eq!(app.status, "z…");

    press(&mut app, KeyCode::Char('r'));

    assert!(
        app.pending_input_op.is_none(),
        "`z` then `r` must not fall through to bare `r` (replace-char one-shot)"
    );
    assert!(app.status.is_empty(), "stale `z…` must clear on a miss");
    assert!(app.pending_chord.is_none());
}
