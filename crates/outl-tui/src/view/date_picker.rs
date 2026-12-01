//! Renderer for the `/date` picker. Pure projection of
//! `DatePickerState`; the keys and the insert live in
//! `actions/date_picker/`.
//!
//! Its own file rather than a section of `view/overlays.rs`, which is at
//! its frozen size baseline — the same reason `view/trash.rs` is.
//!
//! The grid is `outl_actions::date_picker::month_grid`, the one every
//! client draws, so a week that starts on Sunday has the same days in
//! the same cells here as on the desktop and the phone.

use chrono::{Datelike, Weekday};
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

use crate::actions::date_picker::DatePickerState;
use crate::state::App;

const TITLE: &str = " Insert a date · Enter pick · Esc close ";
const HINTS: &str = " h/l day · j/k week · H/L month · t today · : type ";

/// Two-letter weekday labels, starting on `first`.
fn header(first: Weekday) -> String {
    let mut day = first;
    let mut out = Vec::with_capacity(7);
    for _ in 0..7 {
        let label = match day {
            Weekday::Mon => "Mo",
            Weekday::Tue => "Tu",
            Weekday::Wed => "We",
            Weekday::Thu => "Th",
            Weekday::Fri => "Fr",
            Weekday::Sat => "Sa",
            Weekday::Sun => "Su",
        };
        out.push(label);
        day = day.succ();
    }
    out.join(" ")
}

/// The popup body: month title, weekday header, one line per week.
///
/// Cursor in the selected-bullet style (invariant 13: "selected" means
/// one thing), today bold in the heading colour, every other day dim.
pub(crate) fn lines(app: &App, state: &DatePickerState) -> Vec<Line<'static>> {
    let t = &app.theme;
    let cursor = state.cursor;
    let mut out = vec![
        Line::from(Span::styled(
            format!(" {}", cursor.format("%B %Y")),
            t.help_title,
        )),
        Line::from(Span::styled(
            format!(" {}", header(state.week_start)),
            t.dim,
        )),
    ];
    let grid =
        outl_actions::date_picker::month_grid(cursor.year(), cursor.month(), state.week_start);
    for week in grid {
        let mut spans = vec![Span::raw(" ")];
        for (i, cell) in week.iter().enumerate() {
            if i > 0 {
                spans.push(Span::raw(" "));
            }
            let Some(day) = cell else {
                spans.push(Span::raw("  "));
                continue;
            };
            let style = if *day == cursor {
                t.selected_bullet
            } else if *day == state.today {
                t.heading.add_modifier(Modifier::BOLD)
            } else {
                t.dim
            };
            spans.push(Span::styled(format!("{:>2}", day.day()), style));
        }
        out.push(Line::from(spans));
    }
    out
}

pub(crate) fn render_date_picker(
    f: &mut ratatui::Frame<'_>,
    full: Rect,
    app: &App,
    state: &DatePickerState,
) {
    let body = lines(app, state);
    // Sized to its content, not a percentage: a month is at most eight
    // lines and the hints are the widest thing in it.
    let width = (HINTS.chars().count() as u16 + 2).min(full.width);
    let height = (body.len() as u16 + 2).min(full.height);
    let area = Rect {
        x: full.x + full.width.saturating_sub(width) / 2,
        y: full.y + full.height.saturating_sub(height) / 2,
        width,
        height,
    };
    f.render_widget(Clear, area);
    let widget = Paragraph::new(body).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(app.theme.border)
            .title(Span::styled(TITLE, app.theme.help_title))
            .title_bottom(Span::styled(HINTS, app.theme.dim))
            .style(app.theme.popup_style()),
    );
    f.render_widget(widget, area);
}
