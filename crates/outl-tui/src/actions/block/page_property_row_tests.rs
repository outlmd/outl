//! The backlink row of a page-level property names the page root, so no
//! chord on it may write.

use super::test_support::open_slugs;
use crate::state::{App, Mode, View};
use outl_actions::refusal::page_property_row_text;
use tempfile::TempDir;

const SOURCE: &str = "authors:: [[target]]\n\n- body\n";

/// `target` is open with the cursor on the row `source`'s property makes.
/// The page sits between two others, so every move has a sibling to
/// swap with.
fn fixture() -> (App, TempDir) {
    open_slugs(
        &[("before", "- x\n"), ("source", SOURCE), ("target", "- t\n")],
        "target",
    )
}

#[test]
fn every_write_on_a_page_property_row_is_refused() {
    type Chord = fn(&mut App);
    let chords: [(&str, Chord); 10] = [
        ("edit", |app| {
            app.enter_insert(crate::actions::block::insert::InsertCursor::Start)
        }),
        ("delete", App::delete_current),
        ("toggle", App::toggle_todo),
        ("done", App::mark_done),
        ("indent", |app| {
            app.indent_current();
        }),
        ("outdent", |app| {
            app.outdent_current();
        }),
        ("move up", App::move_block_up),
        ("move down", App::move_block_down),
        ("new below", App::create_block_below),
        ("new above", App::create_block_above),
    ];
    for (name, chord) in chords {
        let (mut app, dir) = fixture();
        let page = outl_actions::find_by_slug(&app.workspace, "source").expect("setup");
        let before = outl_actions::page_meta(&app.workspace, page).expect("setup");
        let children = outl_actions::children_of(&app.workspace, page);
        app.status.clear();

        chord(&mut app);

        assert_eq!(app.status, page_property_row_text(), "{name}");
        assert!(matches!(app.mode, Mode::Normal), "{name}");
        assert!(outl_actions::is_live(&app.workspace, page), "{name}");
        let after = outl_actions::page_meta(&app.workspace, page).expect("page survives");
        assert_eq!(after.title, before.title, "{name}");
        assert_eq!(
            outl_actions::children_of(&app.workspace, page),
            children,
            "{name}"
        );
        let md = std::fs::read_to_string(dir.path().join("pages").join("source.md")).unwrap();
        assert_eq!(md, SOURCE, "{name}");
    }
}

#[test]
fn g_o_on_a_page_property_row_opens_the_source_page() {
    let (mut app, dir) = fixture();

    app.open_backlink_context();

    assert_eq!(
        app.view,
        View::Page(dir.path().join("pages").join("source.md"))
    );
    assert!(app.status.starts_with("opened "), "{}", app.status);
}
