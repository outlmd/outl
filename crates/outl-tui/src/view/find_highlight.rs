//! Paint find-in-page matches onto a row that is already styled.
//!
//! A row reaches here as the spans its renderer built (pretty or raw,
//! cursor cell included), so a match is marked on top of whatever the
//! text already looks like: each matched char keeps its base style and
//! has [`Theme::find_match`] (or [`Theme::find_match_current`]) patched
//! over it. A ref stays a ref, a bold word stays bold.
//!
//! Ranges are **char** offsets into [`visible_text`] of the same spans,
//! never into the block's source: a pretty row hides markers, so its
//! visible text is the only thing these offsets can describe.
//!
//! A row is only painted when its block is counted ([`block_counts`]).
//! A pretty row also shows text the block does not hold — a resolved
//! `((ref))`, an embed, a page title, an emoji — and matching that alone
//! marked rows the counter and `n` / `N` never reach. Inside a counted
//! row the marks can still be a superset: borrowed text that matches is
//! painted beside the block's own.
//!
//! Pure, and O(row) per painted row while a highlight is on: it
//! collects the row's visible text and the matcher collects chars, so a
//! row costs a few small allocations whether or not anything matches.

use crate::theme::Theme;
use outl_md::find::find_in_text;
use ratatui::text::Span;
use std::ops::Range;

/// The text a row shows, in the char offsets [`paint_ranges`] takes.
pub(super) fn visible_text(spans: &[Span<'_>]) -> String {
    spans.iter().map(|s| s.content.as_ref()).collect()
}

/// Mark `ranges` on `content`.
///
/// - `ranges`: char offsets into [`visible_text`]`(&content)`, left to
///   right and non-overlapping (what `outl_md::find::find_in_text`
///   returns). A range past the row's end paints what it covers and
///   nothing more.
/// - `current`: index into `ranges` of the match the cursor is on; it
///   gets [`Theme::find_match_current`] instead of [`Theme::find_match`].
/// - `keep`: char offset of a cell left exactly as it is, the block
///   cursor, so the cursor stays visible on a match.
///
/// Empty `ranges` returns `content` unchanged, spans and all.
pub(super) fn paint_ranges(
    content: Vec<Span<'static>>,
    ranges: &[Range<usize>],
    current: Option<usize>,
    keep: Option<usize>,
    theme: &Theme,
) -> Vec<Span<'static>> {
    if ranges.is_empty() {
        return content;
    }
    let mut out = Vec::with_capacity(content.len() + 2 * ranges.len());
    let mut next = 0; // first range that may still cover a char
    let mut offset = 0; // char offset of the span being walked
    for span in content {
        let base = span.style;
        let mut run = String::new();
        let mut run_style = base;
        for ch in span.content.chars() {
            while next < ranges.len() && ranges[next].end <= offset {
                next += 1;
            }
            let style = match ranges.get(next) {
                Some(r) if r.start <= offset && keep != Some(offset) => {
                    let mark = if current == Some(next) {
                        theme.find_match_current()
                    } else {
                        theme.find_match()
                    };
                    base.patch(mark)
                }
                _ => base,
            };
            if !run.is_empty() && style != run_style {
                out.push(Span::styled(std::mem::take(&mut run), run_style));
            }
            run_style = style;
            run.push(ch);
            offset += 1;
        }
        if !run.is_empty() {
            out.push(Span::styled(run, run_style));
        }
    }
    out
}

/// Does the block's own text hold `query`? The same question
/// `outl_md::find::find_in_outline` asks of every block, so a row this
/// says no to is one the counter and `n` / `N` skip.
pub(super) fn block_counts(raw: &str, query: &str) -> bool {
    !find_in_text(raw, query).is_empty()
}

/// Mark every occurrence of `query` on one outline row.
///
/// Matched against the row's own visible text, so it costs one pass
/// over what is on screen and cannot go stale against the page.
/// `cursor` is the row's cursor cell, if it has one: left unstyled, and
/// the match it sits in is the current one.
pub(super) fn highlight_row(
    content: Vec<Span<'static>>,
    query: &str,
    cursor: Option<usize>,
    theme: &Theme,
) -> Vec<Span<'static>> {
    let ranges = find_in_text(&visible_text(&content), query);
    let current = cursor.and_then(|c| ranges.iter().position(|r| r.contains(&c)));
    paint_ranges(content, &ranges, current, cursor, theme)
}

#[cfg(test)]
// One match is a list holding one range, not a range to expand.
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::*;
    use crate::theme::default_theme;
    use ratatui::style::{Color, Modifier, Style};

    /// `(text, style)` per span, to compare whole rows at once.
    fn cells(spans: &[Span<'_>]) -> Vec<(String, Style)> {
        spans
            .iter()
            .map(|s| (s.content.to_string(), s.style))
            .collect()
    }

    fn plain(text: &'static str) -> Span<'static> {
        Span::raw(text)
    }

    #[test]
    fn empty_ranges_are_the_identity() {
        let theme = default_theme();
        let red = Style::default().fg(Color::Red);
        let row = vec![plain("ab"), Span::styled("cd", red)];
        let out = paint_ranges(row.clone(), &[], None, None, &theme);
        assert_eq!(cells(&out), cells(&row));
    }

    #[test]
    fn a_match_inside_one_span_splits_it_in_three() {
        let theme = default_theme();
        let out = paint_ranges(vec![plain("one two three")], &[4..7], None, None, &theme);
        let m = Style::default().patch(theme.find_match());
        assert_eq!(
            cells(&out),
            vec![
                ("one ".into(), Style::default()),
                ("two".into(), m),
                (" three".into(), Style::default()),
            ]
        );
        assert_eq!(visible_text(&out), "one two three");
    }

    #[test]
    fn a_match_across_two_spans_keeps_each_spans_own_style() {
        // `see [[Page]]` pretty: plain text, then a ref. The match
        // "e Pa" crosses the boundary and must not turn the ref plain.
        let theme = default_theme();
        let reff = theme.ref_link;
        let row = vec![plain("see "), Span::styled("Page", reff)];
        let out = paint_ranges(row, &[2..6], None, None, &theme);
        assert_eq!(
            cells(&out),
            vec![
                ("se".into(), Style::default()),
                ("e ".into(), Style::default().patch(theme.find_match())),
                ("Pa".into(), reff.patch(theme.find_match())),
                ("ge".into(), reff),
            ]
        );
    }

    #[test]
    fn the_current_match_takes_the_current_style() {
        let theme = default_theme();
        let out = paint_ranges(vec![plain("ab ab")], &[0..2, 3..5], Some(1), None, &theme);
        assert_eq!(
            cells(&out),
            vec![
                ("ab".into(), Style::default().patch(theme.find_match())),
                (" ".into(), Style::default()),
                (
                    "ab".into(),
                    Style::default().patch(theme.find_match_current())
                ),
            ]
        );
    }

    #[test]
    fn the_cursor_cell_keeps_its_cursor_style() {
        // The block cursor sits on the `b` of a match: it must stay the
        // cursor, or the user loses where they are.
        let theme = default_theme();
        let row = vec![
            plain("a"),
            Span::styled("b", theme.cursor_block),
            plain("c"),
        ];
        let out = paint_ranges(row, &[0..3], Some(0), Some(1), &theme);
        let cur = Style::default().patch(theme.find_match_current());
        assert_eq!(
            cells(&out),
            vec![
                ("a".into(), cur),
                ("b".into(), theme.cursor_block),
                ("c".into(), cur),
            ]
        );
    }

    #[test]
    fn ranges_past_the_end_are_clamped_or_ignored() {
        let theme = default_theme();
        let out = paint_ranges(vec![plain("abc")], &[1..9, 20..25], None, None, &theme);
        assert_eq!(
            cells(&out),
            vec![
                ("a".into(), Style::default()),
                ("bc".into(), Style::default().patch(theme.find_match())),
            ]
        );
    }

    #[test]
    fn wide_and_emoji_chars_split_on_char_boundaries() {
        let theme = default_theme();
        let out = paint_ranges(vec![plain("日本🎉語")], &[1..3], None, None, &theme);
        assert_eq!(
            cells(&out),
            vec![
                ("日".into(), Style::default()),
                ("本🎉".into(), Style::default().patch(theme.find_match())),
                ("語".into(), Style::default()),
            ]
        );
    }

    #[test]
    fn the_match_styles_are_modifiers_over_the_base_colour() {
        let theme = default_theme();
        let base = Style::default().fg(Color::Cyan);
        let out = paint_ranges(vec![Span::styled("x", base)], &[0..1], None, None, &theme);
        assert_eq!(out[0].style.fg, Some(Color::Cyan), "the hue survives");
        assert!(out[0].style.add_modifier.contains(Modifier::REVERSED));
    }

    #[test]
    fn a_row_marks_every_occurrence_and_the_cursor_picks_the_current() {
        let theme = default_theme();
        let out = highlight_row(vec![plain("ab ab")], "ab", Some(3), &theme);
        let m = Style::default().patch(theme.find_match());
        let cur = Style::default().patch(theme.find_match_current());
        assert_eq!(
            cells(&out),
            vec![
                ("ab".into(), m),
                (" a".into(), Style::default()),
                ("b".into(), cur),
            ],
            "the cursor cell keeps its own style, the rest of its match is current"
        );
    }

    #[test]
    fn a_row_without_the_query_is_untouched() {
        let theme = default_theme();
        let row = vec![plain("nothing here")];
        let out = highlight_row(row.clone(), "zz", None, &theme);
        assert_eq!(cells(&out), cells(&row));
    }
}
