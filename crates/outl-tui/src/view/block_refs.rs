//! Renderer for the block-refs overlay (`g b`). A pure projection of
//! [`BlockRefsState`]; the rows, the jump and the keys live in
//! `actions/block_refs.rs`.
//!
//! Its own file rather than a section of `view/overlays.rs`, which is at
//! its frozen size baseline, the reason `view/trash.rs` gives too.

use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

use crate::actions::block_refs::BlockRefsState;
use crate::state::App;

/// First line of `text`: a multi-line block would otherwise push the
/// rows below it out of the window the scroll was computed for.
fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or("")
}

/// The overlay's body, plus the line index the selected row starts on.
///
/// A row is two or three lines (page title, the dim breadcrumb when the
/// block is nested, the text), so the cursor's *line* is not its index,
/// which is what the scroll owner needs. No wrapping: a wrapped line
/// would shift the rows below it and desync that index.
fn lines(app: &App, state: &BlockRefsState) -> (Vec<Line<'static>>, usize) {
    let t = &app.theme;
    let mut out = Vec::new();
    let mut selected_line = 0usize;
    for (i, row) in state.rows.iter().enumerate() {
        let is_selected = i == state.selected;
        if is_selected {
            selected_line = out.len();
        }
        let marker = if is_selected { ">" } else { " " };
        let title = row
            .source_page
            .as_ref()
            .map_or("(no page)", |p| p.title.as_str());
        let title_style = if is_selected { t.help_title } else { t.dim };
        out.push(Line::from(Span::styled(
            format!(" {marker} {title}"),
            title_style,
        )));
        if !row.ancestors.is_empty() {
            let crumbs: Vec<&str> = row.ancestors.iter().map(|c| first_line(&c.text)).collect();
            out.push(Line::from(Span::styled(
                format!("     {}", crumbs.join(" › ")),
                t.dim,
            )));
        }
        out.push(Line::from(format!("     {}", first_line(&row.block_text))));
    }
    (out, selected_line)
}

pub(crate) fn render_block_refs(
    f: &mut ratatui::Frame<'_>,
    full: Rect,
    app: &App,
    state: &BlockRefsState,
) {
    let area = super::overlays::centered_rect(full, 76, 70);
    f.render_widget(Clear, area);
    let (body_lines, selected_line) = lines(app, state);
    let visible = usize::from(area.height.saturating_sub(2));
    let scroll = super::overlays::scroll_to_keep_visible(selected_line, visible);
    let body = Paragraph::new(body_lines).scroll((scroll, 0)).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(app.theme.border)
            .title(Span::styled(
                format!(
                    " Cited by {} · j/k move · Enter open · Esc close ",
                    state.rows.len()
                ),
                app.theme.help_title,
            ))
            .style(app.theme.popup_style()),
    );
    f.render_widget(body, area);
}
