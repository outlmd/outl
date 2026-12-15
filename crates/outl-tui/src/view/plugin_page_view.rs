//! A plugin's text view of the open page, drawn above the outline.
//!
//! Read-only and bounded: it is a section of the scrollable body, not a
//! second pane, so `j` / `k` and the scroll math keep working on the
//! outline below it. [`MAX_SECTION_LINES`] is what keeps a long view
//! from pushing the outline out of reach, since the body scrolls to keep
//! the *selection* on screen and nothing selects a row of this section.
//!
//! What to show is `App::plugin_view`'s answer, rendered when the page
//! was opened; nothing here runs a plugin.

use crate::actions::plugin_page_view::RICH_ONLY_NOTE;
use crate::state::App;
use crate::view::wrap::push_wrapped;
use ratatui::text::{Line, Span};

/// Most rows of view text shown before the rest is elided.
pub(super) const MAX_SECTION_LINES: usize = 12;

/// The lines to draw above the outline: the view's text, a rule, nothing
/// at all when there is no visible text view.
pub(super) fn section_lines(app: &App, width: u16) -> Vec<Line<'static>> {
    let slug = app.current_slug();
    let Some(text) = app.plugin_view.visible_text(&slug) else {
        return Vec::new();
    };
    let mut out: Vec<Line<'static>> = Vec::new();
    let mut sources = text.lines();
    // Stop wrapping once the cap is reached: a view can be thousands of
    // lines and this runs every frame.
    for source in sources.by_ref() {
        let span = Span::raw(source.to_string());
        push_wrapped(Vec::new(), Vec::new(), vec![span], width, None, &mut out);
        if out.len() >= MAX_SECTION_LINES {
            break;
        }
    }
    let cut = out.len() > MAX_SECTION_LINES || sources.next().is_some();
    out.truncate(MAX_SECTION_LINES);
    if cut {
        out.push(Line::from(Span::styled(
            "… more of this view is not shown · g w hides it",
            app.theme.dim,
        )));
    }
    out.push(Line::from(Span::styled(
        "─".repeat(width as usize),
        app.theme.dim,
    )));
    out
}

/// The outline box's title, carrying the one-line note when the page has
/// a view only a GUI client can draw.
pub(super) fn outline_title(app: &App) -> String {
    if app.plugin_view.is_rich_only(&app.current_slug()) {
        format!("Outline · {RICH_ONLY_NOTE}")
    } else {
        "Outline".to_string()
    }
}
