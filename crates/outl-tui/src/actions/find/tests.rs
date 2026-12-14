//! Find in page, driven through the keys a user presses.
//!
//! The fixture is a real workspace: the page is reconciled into the op
//! log, so a fold is an op in the tree and `typing_writes_no_ops` can
//! count the log rather than trust a flag.

use crate::actions::nav::search::LastSearch;
use crate::state::{App, Focus, Mode, Overlay, SearchHit, View};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use outl_core::hlc::HlcGenerator;
use outl_core::{ActorId, Workspace};
use outl_md::reconcile::reconcile_md;
use std::fs;
use tempfile::TempDir;

/// Rows: 0 `alpha needle`, 1 `parent` (folded), 2 `hidden needle`,
/// 3 `between`, 4 `needle and needle`.
const PAGE: &str = "- alpha needle\n- parent\n  - hidden needle\n- between\n- needle and needle\n";

fn open(md: &str) -> (App, TempDir) {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join("pages")).unwrap();
    let path = dir.path().join("pages/p.md");
    fs::write(&path, md).unwrap();
    let actor = ActorId::new();
    let mut ws = Workspace::open_in_memory(actor).unwrap();
    reconcile_md(&mut ws, &HlcGenerator::new(actor), &path, None).unwrap();
    let mut app = App::new_for_tests(
        dir.path().to_path_buf(),
        ws,
        actor,
        crate::theme::default_theme(),
        false,
    )
    .unwrap();
    app.view = View::Page(path);
    app.load_current_no_autorun();
    (app, dir)
}

/// [`PAGE`] with `parent` folded, the cursor on row 3.
fn folded_page() -> (App, TempDir) {
    let (mut app, dir) = open(PAGE);
    let parent = app.id_by_flat[1];
    let hlc = app.hlc.clone();
    outl_actions::set_block_collapsed(&mut app.workspace, &hlc, parent, true).unwrap();
    app.load_current_no_autorun();
    assert!(app.hidden_by_collapse[2], "setup: row 2 is folded away");
    app.selected = 3;
    (app, dir)
}

/// Route a key the way the event loop does: an open overlay first.
fn press(app: &mut App, code: KeyCode, mods: KeyModifiers) {
    let key = KeyEvent::new(code, mods);
    if app.overlay.is_some() {
        crate::input::handle_overlay_key(app, key).unwrap();
        return;
    }
    match app.mode {
        Mode::Normal => {
            crate::input::handle_normal_key(app, key).unwrap();
        }
        Mode::Insert { .. } => crate::input::handle_insert_key(app, key).unwrap(),
        Mode::Visual { .. } => crate::input::handle_visual_key(app, key).unwrap(),
    }
}

fn key(app: &mut App, code: KeyCode) {
    press(app, code, KeyModifiers::NONE);
}

fn type_str(app: &mut App, text: &str) {
    for c in text.chars() {
        key(app, KeyCode::Char(c));
    }
}

fn ctrl_f(app: &mut App) {
    press(app, KeyCode::Char('f'), KeyModifiers::CONTROL);
}

fn bar(app: &App) -> &crate::actions::find::FindState {
    match &app.overlay {
        Some(Overlay::Find(f)) => f,
        other => panic!("the find bar is not open: {other:?}"),
    }
}

#[test]
fn ctrl_f_in_normal_opens_the_bar() {
    let (mut app, _dir) = open(PAGE);
    ctrl_f(&mut app);
    assert!(matches!(app.overlay, Some(Overlay::Find(_))));
}

/// `/` is vim's search key; the slash menu it used to open is on `\`.
#[test]
fn slash_in_normal_opens_the_bar_and_backslash_the_slash_menu() {
    let (mut app, _dir) = open(PAGE);
    key(&mut app, KeyCode::Char('/'));
    assert!(matches!(app.overlay, Some(Overlay::Find(_))));
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Char('\\'));
    assert!(matches!(app.overlay, Some(Overlay::Slash(_))));
}

#[test]
fn the_find_in_page_command_opens_the_bar() {
    let (mut app, _dir) = open(PAGE);
    app.open_command();
    type_str(&mut app, "find-in-page");
    key(&mut app, KeyCode::Enter);
    assert!(matches!(app.overlay, Some(Overlay::Find(_))));
}

#[test]
fn ctrl_f_in_insert_opens_nothing_and_types_nothing() {
    let (mut app, _dir) = open(PAGE);
    key(&mut app, KeyCode::Char('i'));
    assert!(matches!(app.mode, Mode::Insert { .. }));
    ctrl_f(&mut app);
    assert!(app.overlay.is_none());
    let Mode::Insert { buffer, .. } = &app.mode else {
        panic!("still in Insert");
    };
    assert_eq!(buffer.as_string(), "alpha needle");
}

#[test]
fn typing_previews_the_first_visible_match_after_the_origin() {
    let (mut app, _dir) = folded_page();
    ctrl_f(&mut app);
    type_str(&mut app, "needle");
    assert_eq!(app.selected, 4, "row 2 is folded, so the preview skips it");
    assert_eq!(app.cursor_col, 0);
    let f = bar(&app);
    assert_eq!(f.matches.len(), 4, "the folded match still counts");
    assert_eq!(f.folded, 1);
    assert_eq!(f.current, Some(2));
}

#[test]
fn the_preview_wraps_to_the_top() {
    let (mut app, _dir) = open(PAGE);
    app.selected = 4;
    app.cursor_col = 5;
    ctrl_f(&mut app);
    type_str(&mut app, "alpha");
    assert_eq!((app.selected, app.cursor_col), (0, 0));
}

#[test]
fn typing_writes_no_ops() {
    let (mut app, _dir) = folded_page();
    let before = app.workspace.log().len();
    ctrl_f(&mut app);
    type_str(&mut app, "hidden");
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Backspace);
    assert_eq!(app.workspace.log().len(), before);
    assert!(app.hidden_by_collapse[2], "the preview never unfolds");
}

#[test]
fn esc_puts_everything_back() {
    let (mut app, _dir) = folded_page();
    app.cursor_col = 2;
    app.scroll_y = 7;
    ctrl_f(&mut app);
    type_str(&mut app, "needle");
    app.scroll_y = 0;
    key(&mut app, KeyCode::Esc);
    assert!(app.overlay.is_none());
    assert_eq!((app.selected, app.cursor_col, app.scroll_y), (3, 2, 7));
    assert_eq!(app.focus, Focus::Outline);
    assert!(
        app.last_search.is_none(),
        "a cancelled find is not a search"
    );
}

#[test]
fn esc_returns_focus_to_the_backlink_it_left() {
    let (mut app, _dir) = open(PAGE);
    let focus = Focus::Backlink { idx: 0, node: None };
    app.focus = focus.clone();
    ctrl_f(&mut app);
    type_str(&mut app, "between");
    assert_eq!(app.focus, Focus::Outline, "the preview is on the outline");
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.focus, focus);
}

#[test]
fn only_an_edit_re_matches() {
    let (mut app, _dir) = open(PAGE);
    ctrl_f(&mut app);
    type_str(&mut app, "needle");
    if let Some(Overlay::Find(f)) = app.overlay.as_mut() {
        f.matches.clear();
    }
    key(&mut app, KeyCode::Left);
    assert!(bar(&app).matches.is_empty(), "a caret move is not a search");
    key(&mut app, KeyCode::End);
    type_str(&mut app, "x");
    key(&mut app, KeyCode::Backspace);
    assert_eq!(bar(&app).matches.len(), 4);
}

#[test]
fn down_and_up_walk_every_match_and_wrap() {
    let (mut app, _dir) = open(PAGE);
    ctrl_f(&mut app);
    type_str(&mut app, "needle");
    assert_eq!(bar(&app).current, Some(0));
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Down);
    assert_eq!((app.selected, app.cursor_col), (4, 11));
    key(&mut app, KeyCode::Down);
    assert_eq!(app.selected, 0, "wraps to the first");
    key(&mut app, KeyCode::Up);
    assert_eq!((app.selected, app.cursor_col), (4, 11));
}

#[test]
fn enter_on_a_folded_match_unfolds_its_ancestors_and_lands_on_it() {
    let (mut app, _dir) = folded_page();
    let parent = app.id_by_flat[1];
    ctrl_f(&mut app);
    type_str(&mut app, "hidden");
    assert_eq!(app.selected, 3, "the preview cannot show a folded row");
    key(&mut app, KeyCode::Enter);
    assert!(app.overlay.is_none());
    assert!(!app.workspace.tree().is_collapsed(parent));
    assert_eq!(app.selected, 2);
    assert!(!app.hidden_by_collapse[2]);
    assert_eq!(app.cursor_col, 0);
    assert_eq!(app.status, "match 1/1");
}

#[test]
fn enter_on_a_visible_match_writes_nothing() {
    let (mut app, _dir) = folded_page();
    let before = app.workspace.log().len();
    ctrl_f(&mut app);
    type_str(&mut app, "between");
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.workspace.log().len(), before);
    assert_eq!(app.selected, 3);
}

#[test]
fn enter_remembers_the_query_and_n_walks_it() {
    let (mut app, _dir) = open(PAGE);
    ctrl_f(&mut app);
    type_str(&mut app, "needle");
    key(&mut app, KeyCode::Enter);
    assert!(matches!(
        &app.last_search,
        Some(LastSearch::Page { query, highlight: true }) if query == "needle"
    ));
    assert_eq!((app.selected, app.cursor_col), (0, 6));
    key(&mut app, KeyCode::Char('n'));
    assert_eq!((app.selected, app.status.as_str()), (2, "match 2/4"));
    key(&mut app, KeyCode::Char('n'));
    key(&mut app, KeyCode::Char('n'));
    assert_eq!((app.selected, app.cursor_col), (4, 11));
    key(&mut app, KeyCode::Char('n'));
    assert_eq!((app.selected, app.status.as_str()), (0, "match 1/4"));
    key(&mut app, KeyCode::Char('N'));
    assert_eq!((app.selected, app.cursor_col), (4, 11));
    assert_eq!(app.status, "match 4/4");
}

#[test]
fn enter_with_no_match_stays_put_and_says_so() {
    let (mut app, _dir) = open(PAGE);
    app.selected = 3;
    ctrl_f(&mut app);
    type_str(&mut app, "zzz");
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.selected, 3);
    assert_eq!(app.status, "no match for zzz");
}

#[test]
fn n_re_matches_the_page_as_it_is_now() {
    let (mut app, _dir) = open(PAGE);
    ctrl_f(&mut app);
    type_str(&mut app, "between");
    key(&mut app, KeyCode::Enter);
    app.page.blocks[0].text = "between, now".into();
    key(&mut app, KeyCode::Char('n'));
    assert_eq!(app.selected, 0);
    assert_eq!(app.status, "match 1/2");
}

#[test]
fn zoom_confines_the_matches_to_the_window() {
    let (mut app, _dir) = open("- a needle\n- root\n  - needle inside\n- needle after\n");
    app.selected = 1;
    app.zoom_in_on_selected();
    ctrl_f(&mut app);
    type_str(&mut app, "needle");
    let rows: Vec<usize> = bar(&app).matches.iter().map(|m| m.flat_index).collect();
    assert_eq!(rows, vec![2]);
}

#[test]
fn an_uppercase_query_still_ignores_case() {
    let (mut app, _dir) = open("- Needle\n- needle\n");
    ctrl_f(&mut app);
    type_str(&mut app, "needle");
    assert_eq!(bar(&app).matches.len(), 2);
    key(&mut app, KeyCode::Home);
    key(&mut app, KeyCode::Delete);
    type_str(&mut app, "N");
    assert_eq!(bar(&app).matches.len(), 2);
}

#[test]
fn n_after_star_still_walks_workspace_hits() {
    let (mut app, _dir) = open(PAGE);
    let path = app.current_path();
    let hit = |row: usize| SearchHit {
        page_label: "p".into(),
        page_icon: None,
        md_path: path.clone(),
        snippet: String::new(),
        block_path: vec![row],
        score: 1,
    };
    app.last_search = Some(LastSearch::Workspace {
        hits: vec![hit(0), hit(3)],
        cursor: 0,
    });
    key(&mut app, KeyCode::Char('n'));
    assert_eq!(app.status, "hit 2/2");
    assert_eq!(
        app.selected, 4,
        "block_path [3] is the fourth top-level block"
    );
}

#[test]
fn a_workspace_hit_inside_a_folded_block_lands_visible() {
    let (mut app, _dir) = folded_page();
    let hit = SearchHit {
        page_label: "p".into(),
        page_icon: None,
        md_path: app.current_path(),
        snippet: "hidden needle".into(),
        block_path: vec![1, 0],
        score: 1,
    };
    app.last_search = Some(LastSearch::Workspace {
        hits: vec![hit],
        cursor: 0,
    });
    key(&mut app, KeyCode::Char('n'));
    assert_eq!(app.selected, 2);
    assert!(
        !app.hidden_by_collapse[app.selected],
        "a hit used to select a row the outline does not draw"
    );
}

#[test]
fn esc_in_normal_clears_the_highlight_and_n_brings_it_back() {
    let (mut app, _dir) = open(PAGE);
    ctrl_f(&mut app);
    type_str(&mut app, "needle");
    assert_eq!(
        app.find_highlight(),
        Some("needle"),
        "the bar paints as you type"
    );
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.find_highlight(), Some("needle"), "and after Enter");
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.find_highlight(), None);
    key(&mut app, KeyCode::Char('n'));
    assert_eq!(app.find_highlight(), Some("needle"));
}

#[test]
fn a_rename_leaves_a_page_search_alone() {
    let (mut app, _dir) = crate::actions::page_test_support::fresh_app();
    crate::actions::page_test_support::seed(&mut app);
    app.last_search = Some(LastSearch::Page {
        query: "one".into(),
        highlight: true,
    });
    app.rename_current_page("Gamma").unwrap();
    assert!(matches!(
        &app.last_search,
        Some(LastSearch::Page { query, highlight: true }) if query == "one"
    ));
}

#[test]
fn the_outline_paints_matches_and_keeps_the_cursor_cell() {
    use ratatui::style::Modifier;
    let (mut app, _dir) = open(PAGE);
    ctrl_f(&mut app);
    type_str(&mut app, "needle");
    key(&mut app, KeyCode::Enter);
    let (lines, _, _) = crate::view::outline::render_outline(&app.page, &app, 0);
    let text = |l: &ratatui::text::Line<'_>, keep: &dyn Fn(ratatui::style::Style) -> bool| {
        l.spans
            .iter()
            .filter(|s| keep(s.style))
            .map(|s| s.content.to_string())
            .collect::<String>()
    };
    let current = Modifier::REVERSED | Modifier::BOLD | Modifier::UNDERLINED;
    // Row 0 is selected, the block cursor on the `n` of `needle`.
    let cursor = app.theme.cursor_block;
    assert_eq!(
        text(&lines[0], &|s| s == cursor),
        "n",
        "the cursor cell keeps its style"
    );
    assert_eq!(
        text(&lines[0], &|s| s.add_modifier.contains(current)),
        "eedle"
    );
    // Row 4 is a pretty row: both occurrences marked, neither current.
    let last = lines.last().expect("row 4");
    let plain = |s: ratatui::style::Style| {
        s.add_modifier.contains(Modifier::REVERSED) && !s.add_modifier.contains(Modifier::BOLD)
    };
    assert_eq!(text(last, &plain), "needleneedle");
}

/// What an external edit or a peer sync does under an open bar: a new
/// `.md`, reconciled into the log, then the page reparsed.
fn reload_with(app: &mut App, md: &str) {
    let path = app.current_path();
    fs::write(&path, md).unwrap();
    let hlc = app.hlc.clone();
    reconcile_md(&mut app.workspace, &hlc, &path, None).unwrap();
    app.load_current_no_autorun();
}

#[test]
fn a_reload_under_the_bar_re_matches_before_enter() {
    let (mut app, _dir) = folded_page();
    let parent = app.id_by_flat[1];
    ctrl_f(&mut app);
    type_str(&mut app, "between");
    // A block lands on top: the old row 3 is now `hidden needle`.
    reload_with(&mut app, &format!("- new top\n{PAGE}"));
    assert!(app.overlay.is_some(), "the bar survives the reload");
    let before = app.workspace.log().len();
    key(&mut app, KeyCode::Enter);
    assert_eq!(
        app.workspace.log().len(),
        before,
        "a visible match writes nothing"
    );
    assert!(app.workspace.tree().is_collapsed(parent));
    assert_eq!(app.page.blocks[3].text, "between");
    assert_eq!((app.selected, app.status.as_str()), (4, "match 1/1"));
}

#[test]
fn esc_after_the_page_shrank_under_the_bar_stays_on_the_page() {
    let (mut app, _dir) = open(PAGE);
    app.selected = 4;
    app.cursor_col = 9;
    ctrl_f(&mut app);
    type_str(&mut app, "needle");
    reload_with(&mut app, "- one\n");
    key(&mut app, KeyCode::Esc);
    assert_eq!((app.selected, app.cursor_col), (0, 3));
}

#[test]
fn n_onto_a_folded_page_match_unfolds_and_lands_on_it() {
    let (mut app, _dir) = folded_page();
    let parent = app.id_by_flat[1];
    app.selected = 0;
    ctrl_f(&mut app);
    type_str(&mut app, "needle");
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.status, "match 1/4");
    key(&mut app, KeyCode::Char('n'));
    assert_eq!((app.selected, app.status.as_str()), (2, "match 2/4"));
    assert!(!app.hidden_by_collapse[2], "the cursor is on a drawn row");
    assert!(!app.workspace.tree().is_collapsed(parent));
}

#[test]
fn a_hit_whose_fold_cannot_open_parks_on_the_fold_and_says_why() {
    let (mut app, _dir) = folded_page();
    app.id_by_flat.truncate(2); // row 2 has no id: `reveal_row` refuses
    assert!(!app.land_on_hit_row(2));
    assert_eq!(app.selected, 1, "the folded block hiding the hit");
    assert!(app.status.contains("not saved yet"), "{}", app.status);
}

/// Does any span on `line` carry the find marks' modifier?
fn painted(line: &ratatui::text::Line<'_>) -> bool {
    use ratatui::style::Modifier;
    line.spans
        .iter()
        .any(|s| s.style.add_modifier.contains(Modifier::REVERSED))
}

#[test]
fn the_row_being_edited_is_never_painted() {
    let (mut app, _dir) = open(PAGE);
    ctrl_f(&mut app);
    type_str(&mut app, "needle");
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Char('i'));
    assert!(matches!(app.mode, Mode::Insert { .. }));
    assert!(app.find_highlight().is_some(), "the highlight is still on");
    let (lines, _, _) = crate::view::outline::render_outline(&app.page, &app, 0);
    assert!(!painted(&lines[0]), "the caret owns the row being typed in");
    assert!(
        painted(lines.last().expect("row 4")),
        "other rows still are"
    );
}

#[test]
fn a_ref_whose_source_matches_is_not_painted() {
    use outl_md::block_index::IdentifiedNode;
    use outl_md::index::{PageEntry, WorkspaceIndex};
    let src = std::path::PathBuf::from("pages/src.md");
    let mut index = WorkspaceIndex::default();
    index.insert_page(PageEntry {
        path: src.clone(),
        slug: "src".into(),
        title: "src".into(),
        icon: None,
        is_journal: false,
        is_template: false,
        pinned: false,
        page_type: None,
        aliases: Vec::new(),
    });
    let source = IdentifiedNode {
        id: outl_core::id::NodeId::new(),
        text: "deploy notes".into(),
        properties: Vec::new(),
        children: Vec::new(),
    };
    index.collect_page_blocks_from_tree("src", &src, &[source]);
    let handle = index
        .iter_blocks()
        .next()
        .expect("indexed")
        .ref_handle
        .clone();
    let (mut app, _dir) = open(&format!("- see (({handle}))\n- tail\n"));
    app.index = index;
    app.selected = 1;
    ctrl_f(&mut app);
    type_str(&mut app, "deploy");
    assert!(
        bar(&app).matches.is_empty(),
        "the block's own text has no `deploy`"
    );
    let (lines, _, _) = crate::view::outline::render_outline(&app.page, &app, 0);
    let row: String = lines[0].spans.iter().map(|s| s.content.as_ref()).collect();
    assert!(row.contains("deploy notes"), "the ref resolves: {row}");
    assert!(
        !painted(&lines[0]),
        "a mark the counter and `n` never reach"
    );
}
