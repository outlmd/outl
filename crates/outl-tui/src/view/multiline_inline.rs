//! A `==highlight==` may cross manual line breaks, but outline rows are
//! tokenized one at a time and would never see both markers. In pretty
//! mode the whole block is tokenized once and painted row by row.

use crate::icons::IconSet;
use crate::theme::Theme;
use crate::view::inline::render_markdown_inline;
use outl_md::view::{BlockRow, BlockRowKind};
use ratatui::text::Span;

/// Split rendered spans on `\n` into one `Vec` per row, keeping each
/// span's style on every piece.
pub(crate) fn split_spans_on_newline(spans: Vec<Span<'static>>) -> Vec<Vec<Span<'static>>> {
    let mut rows: Vec<Vec<Span<'static>>> = vec![Vec::new()];
    for span in spans {
        let mut parts = span.content.split('\n');
        if let Some(first) = parts.next() {
            if !first.is_empty() {
                if let Some(row) = rows.last_mut() {
                    row.push(Span::styled(first.to_string(), span.style));
                }
            }
        }
        for part in parts {
            let mut row = Vec::new();
            if !part.is_empty() {
                row.push(Span::styled(part.to_string(), span.style));
            }
            rows.push(row);
        }
    }
    rows
}

/// Per-row spans for a block whose `==` markers may straddle rows, or
/// `None` when the normal per-row path applies. Gated on `==` plus `\n`
/// so every other block pays nothing.
pub(crate) fn render_whole_block(
    pretty: bool,
    text: &str,
    rows: &[BlockRow<'_>],
    theme: &Theme,
    index: &outl_md::index::WorkspaceIndex,
    icons: &IconSet,
) -> Option<Vec<Vec<Span<'static>>>> {
    let plain_rows = rows
        .iter()
        .all(|r| matches!(r.kind, BlockRowKind::Bullet | BlockRowKind::Continuation));
    if !(pretty && plain_rows && text.contains("==") && text.contains('\n')) {
        return None;
    }
    let split = split_spans_on_newline(render_markdown_inline(text, theme, index, icons));
    (split.len() == rows.len()).then_some(split)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::default_theme;
    use outl_md::view::block_to_rows;

    #[test]
    fn multiline_highlight_keeps_style_on_both_rows() {
        let theme = default_theme();
        let idx = outl_md::index::WorkspaceIndex::default();
        let text = "==one\ntwo==";
        let rows = block_to_rows(text, 0, None);
        let out = render_whole_block(true, text, &rows, &theme, &idx, &IconSet::default())
            .expect("whole-block path");
        assert_eq!(out.len(), 2);
        for (row, word) in out.iter().zip(["one", "two"]) {
            assert!(
                row.iter()
                    .any(|s| s.content == word && s.style == theme.highlight),
                "{word} lost the highlight style: {row:?}"
            );
            assert!(row.iter().all(|s| !s.content.contains("==")));
        }
    }

    #[test]
    fn other_blocks_keep_the_per_row_path() {
        let theme = default_theme();
        let idx = outl_md::index::WorkspaceIndex::default();
        let rows = block_to_rows("a\nb", 0, None);
        assert!(
            render_whole_block(true, "a\nb", &rows, &theme, &idx, &IconSet::default()).is_none()
        );
    }
}
