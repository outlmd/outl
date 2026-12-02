//! The raw, cursor-bearing render of one block row.
//!
//! Insert mode (caret) and the Normal-mode block cursor both paint the
//! row's source text rather than the pretty render, so columns match
//! what the user typed. An Insert-mode selection (`Shift+arrows`) is
//! painted here too, with the selected-bullet token: the same
//! background the outline already uses for "this is what you have
//! selected", so the theme means one thing for it (invariant 13).
//!
//! Every overlay query field draws through [`query_line`], which is this
//! same row painter, so a query's caret looks like Insert mode's.

use crate::edit_buffer::EditBuffer;
use crate::theme::Theme;
use crate::view::inline::highlight_inline;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use std::borrow::Cow;
use std::ops::Range;

/// Cursor visual style: `Caret` is Insert mode (see
/// `Theme::cursor_caret_on_char`),
/// `Block` the inverted single-char box on the selected block in
/// Normal mode.
#[derive(Debug, Clone, Copy)]
pub(super) enum CursorStyle {
    Caret,
    Block,
}

/// The part of a buffer-wide char `selection` that falls on a row of
/// `row_len` chars starting at char `row_start`, in row-local chars.
pub(super) fn row_selection(
    selection: &Range<usize>,
    row_start: usize,
    row_len: usize,
) -> Option<Range<usize>> {
    let start = selection.start.max(row_start);
    let end = selection.end.min(row_start + row_len);
    (start < end).then(|| start - row_start..end - row_start)
}

/// Draw one raw row: the optional cursor at `col` (a char index into
/// `text`) and the optional `selection` (row-local chars).
///
/// The row is cut at the cursor and selection edges. The cursor cell
/// paints the character it lands on (or a `▏` past the end), selected
/// spans take the selection style, the rest is inline-highlighted.
/// The cursor wins over the selection on the cell they share, so the
/// caret stays visible inside a selection.
///
/// Returns the [`Style`] it painted the cursor cell with, which
/// [`crate::view::wrap::push_wrapped`] needs to tell that cell apart
/// from a discardable separator when the row wraps on a space (#320).
/// `None` when there is no cursor on the row.
pub(super) fn emit_raw_row(
    text: &str,
    cursor: Option<(usize, CursorStyle)>,
    selection: Option<Range<usize>>,
    theme: &Theme,
    spans: &mut Vec<Span<'static>>,
) -> Option<Style> {
    let bytes: Vec<usize> = text
        .char_indices()
        .map(|(i, _)| i)
        .chain([text.len()])
        .collect();
    let len = bytes.len() - 1;

    let mut cuts = vec![0, len];
    if let Some((col, _)) = cursor {
        cuts.extend([col.min(len), (col + 1).min(len)]);
    }
    if let Some(sel) = &selection {
        cuts.extend([sel.start.min(len), sel.end.min(len)]);
    }
    cuts.sort_unstable();
    cuts.dedup();

    // Neither cursor adds a cell: each paints the character it lands
    // on. Past the end there is no character to paint, so both fall
    // back to a `▏` — appended after the last cell it has nothing to
    // its right to shift.
    let (on_char, past_end) = match cursor.map(|(_, style)| style) {
        Some(CursorStyle::Caret) => (theme.cursor_caret_on_char(), theme.cursor_caret),
        Some(CursorStyle::Block) => (theme.cursor_block, theme.cursor_block),
        None => (theme.cursor_block, theme.cursor_block),
    };
    let cursor_col = cursor.map(|(col, _)| col);

    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let piece = &text[bytes[a]..bytes[b]];
        let selected = selection
            .as_ref()
            .is_some_and(|s| s.start <= a && b <= s.end);
        if cursor_col == Some(a) {
            // The cursor cell inside a selection keeps both looks, or a
            // leftward selection would read one character short.
            let style = if selected {
                theme.selected_bullet.patch(on_char)
            } else {
                on_char
            };
            spans.push(Span::styled(piece.to_string(), style));
        } else if selected {
            spans.push(Span::styled(piece.to_string(), theme.selected_bullet));
        } else {
            spans.extend(highlight_inline(piece, theme));
        }
    }

    match cursor_col {
        Some(col) if col >= len => {
            spans.push(Span::styled("▏", past_end));
            Some(past_end)
        }
        Some(_) => Some(on_char),
        None => None,
    }
}

/// One overlay query field: `prefix` in the title style, then `buf`
/// with the caret on the char it sits before (`▏` past the end).
///
/// The one renderer for every query field (search, quick switch, `:`
/// line, `/` menu, templates), built on [`emit_raw_row`] so there is
/// one caret painter in this client, not one per overlay.
pub(super) fn query_line(
    prefix: impl Into<Cow<'static, str>>,
    buf: &EditBuffer,
    theme: &Theme,
) -> Line<'static> {
    let mut spans = vec![Span::styled(prefix.into(), theme.help_title)];
    let cursor = Some((buf.cursor, CursorStyle::Caret));
    emit_raw_row(&buf.as_string(), cursor, None, theme, &mut spans);
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::default_theme;

    #[test]
    fn a_query_line_paints_the_caret_on_the_char_it_sits_before() {
        let theme = default_theme();
        let mut buf = EditBuffer::from_text("abc");
        buf.cursor = 1;
        let line = query_line(" / ", &buf, &theme);
        assert_eq!(text_of(&line.spans), " / abc", "no `▏` spliced mid-query");
        assert_eq!(line.spans[0].style, theme.help_title);
        let caret: Vec<&str> = line
            .spans
            .iter()
            .filter(|s| s.style == theme.cursor_caret_on_char())
            .map(|s| s.content.as_ref())
            .collect();
        assert_eq!(caret, vec!["b"]);
    }

    #[test]
    fn a_query_line_with_the_caret_at_the_end_keeps_the_bar() {
        let theme = default_theme();
        let line = query_line(" : ", &EditBuffer::from_text("date "), &theme);
        assert_eq!(text_of(&line.spans), " : date ▏");
        let last = line.spans.last().expect("the caret span");
        assert_eq!(last.style, theme.cursor_caret);
    }

    fn text_of(spans: &[Span<'_>]) -> String {
        spans.iter().map(|s| s.content.as_ref()).collect()
    }

    #[test]
    fn row_selection_clips_to_the_row() {
        // Buffer "ab\ncd": row 1 starts at char 3.
        assert_eq!(row_selection(&(1..5), 0, 2), Some(1..2));
        assert_eq!(row_selection(&(1..5), 3, 2), Some(0..2));
        assert_eq!(row_selection(&(0..2), 3, 2), None);
        assert_eq!(
            row_selection(&(2..3), 0, 2),
            None,
            "the newline alone is not a span"
        );
    }

    #[test]
    fn the_selected_span_takes_the_selection_style_and_the_rest_does_not() {
        let theme = default_theme();
        let mut spans = Vec::new();
        let cell = emit_raw_row(
            "see docs here",
            Some((4, CursorStyle::Caret)),
            Some(4..8),
            &theme,
            &mut spans,
        );
        assert_eq!(text_of(&spans), "see docs here");
        let selected: String = spans
            .iter()
            .filter(|s| s.style == theme.selected_bullet)
            .map(|s| s.content.as_ref())
            .collect();
        assert_eq!(
            selected, "ocs",
            "plain selected cells take the selection style"
        );
        let cursor_cell_style = theme.selected_bullet.patch(theme.cursor_caret_on_char());
        let with_both: String = spans
            .iter()
            .filter(|s| s.style == cursor_cell_style)
            .map(|s| s.content.as_ref())
            .collect();
        assert_eq!(
            with_both, "d",
            "the cursor cell carries selection and caret"
        );
        assert_eq!(cell, Some(theme.cursor_caret_on_char()));
    }

    #[test]
    fn a_selection_without_the_cursor_on_the_row_still_paints() {
        let theme = default_theme();
        let mut spans = Vec::new();
        let cell = emit_raw_row("abcd", None, Some(1..3), &theme, &mut spans);
        assert_eq!(cell, None);
        assert_eq!(text_of(&spans), "abcd");
        let selected: String = spans
            .iter()
            .filter(|s| s.style == theme.selected_bullet)
            .map(|s| s.content.as_ref())
            .collect();
        assert_eq!(selected, "bc");
    }

    #[test]
    fn no_selection_leaves_the_text_and_cursor_cell_as_before() {
        let theme = default_theme();
        let mut spans = Vec::new();
        let cell = emit_raw_row(
            "abc",
            Some((3, CursorStyle::Caret)),
            None,
            &theme,
            &mut spans,
        );
        assert_eq!(text_of(&spans), "abc▏");
        assert_eq!(cell, Some(theme.cursor_caret));
        assert!(spans.iter().all(|s| s.style != theme.selected_bullet));
    }

    #[test]
    fn selections_are_cut_on_chars_not_bytes() {
        let theme = default_theme();
        let mut spans = Vec::new();
        emit_raw_row("a🎉b", None, Some(1..2), &theme, &mut spans);
        let selected: String = spans
            .iter()
            .filter(|s| s.style == theme.selected_bullet)
            .map(|s| s.content.as_ref())
            .collect();
        assert_eq!(selected, "🎉");
    }
}
