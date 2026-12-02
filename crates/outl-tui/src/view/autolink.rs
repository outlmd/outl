//! A URL typed as plain text (`https://x.com`, `<https://x.com>`),
//! as the terminal draws it.
//!
//! Detection is `outl_md`'s (`InlineTok::Autolink`); this module only
//! owns the cursor-bearing spans, beside `view::inline`'s two arms,
//! the same split `view::embed` makes for `![[page]]`. The pretty render
//! is one span in `md_link`, the colour `[text](url)` already uses, and
//! `g x` opens it through `outl_md::link_at_cursor` like any link.

use crate::theme::Theme;
use ratatui::text::Span;

/// The cursor-bearing render: the source verbatim, the `<` `>` of the
/// angled spelling dimmed, so the visible cursor's columns stay 1:1
/// with the source bytes.
pub(crate) fn autolink_raw(url: &str, angled: bool, theme: &Theme) -> Vec<Span<'static>> {
    let url = Span::styled(url.to_owned(), theme.md_link);
    if !angled {
        return vec![url];
    }
    vec![
        Span::styled("<".to_owned(), theme.dim),
        url,
        Span::styled(">".to_owned(), theme.dim),
    ]
}

#[cfg(test)]
mod tests {
    use crate::icons::IconSet;
    use crate::theme::default_theme;
    use crate::view::inline::{highlight_inline, render_markdown_inline};
    use ratatui::text::Span;

    const TEXT: &str = "Tema: Goals (Adam) https://adam.ci/train/goals-do-not-work/.";
    const URL: &str = "https://adam.ci/train/goals-do-not-work/";

    fn joined(spans: &[Span<'_>]) -> String {
        spans.iter().map(|s| s.content.as_ref()).collect()
    }

    fn url_span<'a>(spans: &'a [Span<'a>], url: &str) -> &'a Span<'a> {
        spans
            .iter()
            .find(|s| s.content == url)
            .expect("the URL is its own span")
    }

    #[test]
    fn the_pretty_render_paints_a_typed_url_as_a_link() {
        let theme = default_theme();
        let index = outl_md::index::WorkspaceIndex::default();
        let spans = render_markdown_inline(TEXT, &theme, &index, &IconSet::default());
        assert_eq!(joined(&spans), TEXT, "no character added or dropped");
        assert_eq!(url_span(&spans, URL).style, theme.md_link);
    }

    #[test]
    fn the_pretty_render_drops_the_angle_brackets() {
        let theme = default_theme();
        let index = outl_md::index::WorkspaceIndex::default();
        let spans =
            render_markdown_inline("see <https://x.com>", &theme, &index, &IconSet::default());
        assert_eq!(joined(&spans), "see https://x.com");
        assert_eq!(url_span(&spans, "https://x.com").style, theme.md_link);
    }

    #[test]
    fn the_cursor_bearing_render_keeps_the_source_verbatim() {
        let theme = default_theme();
        for text in [TEXT, "see <https://x.com> ok", "café 🎉 https://x.com/ação"] {
            let spans = highlight_inline(text, &theme);
            assert_eq!(joined(&spans), text, "columns must stay 1:1 with {text:?}");
        }
        let spans = highlight_inline(TEXT, &theme);
        assert_eq!(url_span(&spans, URL).style, theme.md_link);
    }

    #[test]
    fn a_url_inside_code_is_still_code() {
        let theme = default_theme();
        let spans = highlight_inline("`https://x.com`", &theme);
        assert!(spans.iter().all(|s| s.style != theme.md_link));
    }
}
