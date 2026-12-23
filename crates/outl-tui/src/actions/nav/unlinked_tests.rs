use std::fs;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use outl_core::hlc::HlcGenerator;
use outl_core::{ActorId, Workspace};
use outl_md::reconcile::reconcile_md;
use tempfile::TempDir;

use crate::input::handle_normal_key;
use crate::state::{App, Focus, View};

/// `pages/target.md` on screen, named in plain text by two blocks of
/// `pages/source.md`, over a plain index.
fn mentioned_twice() -> (App, TempDir) {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join("pages")).unwrap();
    let target = dir.path().join("pages").join("target.md");
    let source = dir.path().join("pages").join("source.md");
    fs::write(&target, "- body\n").unwrap();
    fs::write(&source, "- first target here\n- second target here\n").unwrap();

    let actor = ActorId::new();
    let mut ws = Workspace::open_in_memory(actor).unwrap();
    let hlc = HlcGenerator::new(actor);
    reconcile_md(&mut ws, &hlc, &target, None).unwrap();
    reconcile_md(&mut ws, &hlc, &source, None).unwrap();
    let metas = outl_actions::list_pages(&ws);
    let index = outl_actions::build_backlink_index_from_disk(&metas, dir.path());

    let mut app = App::new_for_tests(
        dir.path().to_path_buf(),
        ws,
        actor,
        crate::theme::default_theme(),
        false,
    )
    .unwrap();
    app.view = View::Page(target);
    app.load_current_no_autorun();
    *app.backlink_index.borrow_mut() = Some(index);
    app.backlink_index_rx = None;
    (app, dir)
}

fn key(app: &mut App, code: KeyCode, mods: KeyModifiers) {
    handle_normal_key(app, KeyEvent::new(code, mods)).unwrap();
}

fn press(app: &mut App, keys: &str) {
    for c in keys.chars() {
        key(app, KeyCode::Char(c), KeyModifiers::NONE);
    }
}

fn open(app: &mut App) {
    press(app, "gu");
    for _ in 0..500 {
        if !app.has_pending_backlink_index() {
            return;
        }
        app.poll_backlink_index_updates();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the index build did not finish");
}

fn rows(app: &App) -> usize {
    app.unlinked_listing().map_or(0, |l| l.rows.len())
}

#[test]
fn closed_by_default_over_a_plain_index() {
    let (app, _d) = mentioned_twice();
    assert!(!app.unlinked_is_open());
    assert!(!app.backlink_index.borrow().as_ref().unwrap().has_unlinked());
}

#[test]
fn opening_lists_and_an_unchanged_read_looks_nothing_up() {
    let (mut app, _d) = mentioned_twice();
    open(&mut app);
    assert_eq!(rows(&app), 2);
    let lookups = app.unlinked.lookups();
    assert_eq!(rows(&app), 2);
    assert_eq!(app.unlinked.lookups(), lookups);
}

#[test]
fn j_and_k_cross_the_section_without_backlinks() {
    let (mut app, _d) = mentioned_twice();
    open(&mut app);
    press(&mut app, "j");
    assert_eq!(app.focus, Focus::Unlinked { idx: 0 });
    press(&mut app, "jj");
    assert_eq!(app.focus, Focus::Unlinked { idx: 1 });
    press(&mut app, "kk");
    assert_eq!(app.focus, Focus::Outline);
}

#[test]
fn enter_links_and_the_index_stays_inside_the_list() {
    let (mut app, dir) = mentioned_twice();
    open(&mut app);
    press(&mut app, "jj");
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(rows(&app), 1, "{}", app.status);
    assert_eq!(app.focus, Focus::Unlinked { idx: 0 });
    assert_eq!(app.backlinks_count_for_current(), 1);
    let source = fs::read_to_string(dir.path().join("pages").join("source.md")).unwrap();
    assert!(source.contains("[[target]]"), "{source}");

    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(rows(&app), 0);
    assert!(!matches!(app.focus, Focus::Unlinked { .. }));
}

#[test]
fn another_page_closes_the_section() {
    let (mut app, dir) = mentioned_twice();
    open(&mut app);
    app.view = View::Page(dir.path().join("pages").join("source.md"));
    app.load_current_no_autorun();
    assert!(!app.unlinked_is_open());
}

#[test]
fn mutating_keys_on_a_row_write_no_op() {
    let (mut app, _d) = mentioned_twice();
    open(&mut app);
    press(&mut app, "j");
    let ops = app.workspace.log().len();
    let blocks = app.page.blocks.clone();
    for keys in ["dd", "x", "X", "D", "C", "S", "s", "rz", "o", "O", "J", "K"] {
        press(&mut app, keys);
    }
    for keys in [
        "i", "a", "A", "u", "p", "P", "c", "V", "~", "zR", "zM", "gD", "gr", "gR", "gP", "gx",
    ] {
        press(&mut app, keys);
    }
    for (code, mods) in [
        (KeyCode::Tab, KeyModifiers::NONE),
        (KeyCode::BackTab, KeyModifiers::SHIFT),
        (KeyCode::Enter, KeyModifiers::CONTROL),
        (KeyCode::Char('t'), KeyModifiers::CONTROL),
        (KeyCode::Char('r'), KeyModifiers::CONTROL),
        (KeyCode::Down, KeyModifiers::ALT),
    ] {
        key(&mut app, code, mods);
    }
    app.flush_pending_save();
    assert_eq!(app.workspace.log().len(), ops);
    assert_eq!(app.page.blocks, blocks);
    assert_eq!(app.focus, Focus::Unlinked { idx: 0 });
}
