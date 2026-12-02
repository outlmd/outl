//! The find-in-page bar: a three-row box at the bottom, the `:` line's
//! shape, holding the query and where the selection is among the
//! matches. The marks on the outline itself are `find_highlight`'s.

use crate::actions::find::FindState;
use crate::state::App;
use crate::view::edit_line::query_line;
use ratatui::layout::Rect;
use ratatui::text::Span;
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

pub(super) fn render_find_bar(f: &mut ratatui::Frame<'_>, full: Rect, app: &App, s: &FindState) {
    let h = 3u16;
    let area = Rect {
        x: full.x,
        y: full.y + full.height.saturating_sub(h),
        width: full.width,
        height: h,
    };
    f.render_widget(Clear, area);
    let mut line = query_line(" / ", &s.query, &app.theme);
    line.spans.push(Span::styled(counter(s), app.theme.dim));
    let bar = Paragraph::new(line)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(app.theme.border),
        )
        .style(app.theme.popup_style());
    f.render_widget(bar, area);
}

/// `match 3/12 (2 folded)`, `no match`, or nothing before a query.
/// Folded matches count: `↓` reaches them and `Enter` unfolds one.
fn counter(s: &FindState) -> String {
    if s.needle.is_empty() {
        return String::new();
    }
    let Some(i) = s.current else {
        return "   no match".into();
    };
    let mut out = format!("   match {}/{}", i + 1, s.matches.len());
    if s.folded > 0 {
        out.push_str(&format!(" ({} folded)", s.folded));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::counter;
    use crate::actions::find::{FindState, Origin};
    use crate::edit_buffer::EditBuffer;
    use crate::state::Focus;
    use outl_md::find::FindMatch;

    fn state(needle: &str, matches: usize, current: Option<usize>, folded: usize) -> FindState {
        FindState {
            query: EditBuffer::from_text(needle),
            needle: needle.into(),
            origin: Origin {
                selected: 0,
                cursor_col: 0,
                focus: Focus::Outline,
                scroll_y: 0,
            },
            matches: (0..matches)
                .map(|i| FindMatch {
                    flat_index: i,
                    range: 0..1,
                })
                .collect(),
            current,
            folded,
        }
    }

    #[test]
    fn an_empty_query_says_nothing() {
        assert_eq!(counter(&state("", 0, None, 0)), "");
    }

    #[test]
    fn a_query_with_no_match_says_so() {
        assert_eq!(counter(&state("zz", 0, None, 0)), "   no match");
    }

    #[test]
    fn the_counter_names_the_current_match_and_the_folded_ones() {
        assert_eq!(counter(&state("a", 12, Some(2), 0)), "   match 3/12");
        assert_eq!(
            counter(&state("a", 12, Some(2), 2)),
            "   match 3/12 (2 folded)"
        );
    }
}
