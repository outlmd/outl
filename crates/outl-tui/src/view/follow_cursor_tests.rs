//! The viewport follows the cursor across the whole scroll region:
//! the outline, then the inline backlinks below it.
//!
//! The desktop shipped with only the outline followed, so `j` past the
//! last block walked the backlinks below the fold while the page stayed
//! put. The TUI never had that bug, because `render_main` picks the
//! selected line from `Focus` and runs one scroll rule over the joined
//! region; but nothing pinned it, so a refactor of that `match` could
//! have reintroduced it with every test green.
//!
//! The real render path, on purpose: the scroll offset is computed
//! inside `render_main`, so a test on `move_selection` alone would pass
//! whether or not the view keeps the cursor on screen.

use crate::actions::block::test_support::open_slugs;
use crate::state::{App, Focus};
use ratatui::backend::TestBackend;
use ratatui::Terminal;

const OUTLINE_BLOCKS: usize = 8;
const CITING_PAGES: usize = 30;

fn screen(app: &mut App, terminal: &mut Terminal<TestBackend>) -> String {
    terminal
        .draw(|f| crate::view::render_app(f, app))
        .expect("draw");
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect()
}

/// The text the cursor's row must show, whichever region it is in.
fn cursor_label(app: &App) -> String {
    match &app.focus {
        Focus::Outline => format!("outline block {:02}", app.selected + 1),
        Focus::Unlinked { idx } => format!("unlinked {idx}"),
        Focus::Backlink { idx, .. } => {
            let text = &app.backlinks_for_current()[*idx].source_block.text;
            // `[[target]]` renders without its brackets; the label is
            // the part before it, which is drawn verbatim.
            text.split(" [[").next().expect("split").to_string()
        }
    }
}

#[test]
fn j_keeps_the_cursor_on_screen_through_the_outline_and_the_backlinks() {
    let target: String = (1..=OUTLINE_BLOCKS)
        .map(|i| format!("- outline block {i:02}\n"))
        .collect();
    let sources: Vec<(String, String)> = (1..=CITING_PAGES)
        .map(|i| (format!("s{i:02}"), format!("- cite {i:02} [[target]]\n")))
        .collect();
    let mut pages: Vec<(&str, &str)> = vec![("target", target.as_str())];
    pages.extend(sources.iter().map(|(s, md)| (s.as_str(), md.as_str())));
    let (mut app, _dir) = open_slugs(&pages, "target");
    assert_eq!(app.backlinks_for_current().len(), CITING_PAGES, "setup");

    app.focus = Focus::Outline;
    app.selected = 0;
    // Short enough that the backlinks start below the fold.
    let mut terminal = Terminal::new(TestBackend::new(90, 18)).expect("terminal");
    let first = screen(&mut app, &mut terminal);
    assert!(first.contains("outline block 01"), "setup: {first}");

    let mut reached_backlinks = false;
    let mut last_focus = None;
    for step in 0..(OUTLINE_BLOCKS + CITING_PAGES * 2) {
        app.move_selection(1);
        let now = (app.focus.clone(), app.selected);
        if last_focus.as_ref() == Some(&now) {
            break;
        }
        last_focus = Some(now);
        reached_backlinks |= matches!(app.focus, Focus::Backlink { .. });

        let painted = screen(&mut app, &mut terminal);
        let label = cursor_label(&app);
        assert!(
            painted.contains(&label),
            "step {step}: the cursor is on `{label}` and the screen does not show it \
             (scroll_y = {}): {painted}",
            app.scroll_y
        );
    }

    assert!(
        reached_backlinks,
        "setup: `j` never crossed into the backlinks"
    );
    assert!(
        matches!(app.focus, Focus::Backlink { idx, .. } if idx == CITING_PAGES - 1),
        "setup: the walk stopped before the last backlink: {:?}",
        app.focus
    );
    assert!(app.scroll_y > 0, "the page never scrolled");
}
