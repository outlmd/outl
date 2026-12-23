use super::*;
use crate::theme::default_theme;

fn empty_index() -> outl_md::index::WorkspaceIndex {
    outl_md::index::WorkspaceIndex::default()
}

/// A quoted bullet must lead with the `│ ` bar before any other
/// content. The TODO checkbox slots in after the bar so a quoted
/// open task reads as `│ ☐ body`.
#[test]
fn pretty_render_emits_quote_bar_first() {
    let theme = default_theme();
    let idx = empty_index();
    let spans = render_pretty_block_text("> hello", &theme, &idx, &IconSet::default());
    assert!(
        spans
            .first()
            .map(|s| s.content.starts_with('│'))
            .unwrap_or(false),
        "expected leading │ bar, got {spans:#?}",
    );
}

#[test]
fn pretty_render_composes_quote_and_todo() {
    let theme = default_theme();
    let idx = empty_index();
    let spans = render_pretty_block_text("> TODO ship it", &theme, &idx, &IconSet::default());
    // First span: quote bar. Second: TODO checkbox.
    assert!(spans
        .first()
        .map(|s| s.content.starts_with('│'))
        .unwrap_or(false));
    assert!(
        spans.iter().any(|s| s.content.contains('☐')),
        "expected ☐ checkbox span somewhere after the bar, got {spans:#?}",
    );
}

/// `TODO > body` must paint both checkbox and quote bar — the
/// user can author the prefixes in either order. Regression for
/// the screenshot where the TUI rendered `☐ > foo` literally
/// instead of `│ ☐ foo` when TODO came before quote.
#[test]
fn pretty_render_accepts_todo_before_quote() {
    let theme = default_theme();
    let idx = empty_index();
    let spans = render_pretty_block_text("TODO > ship it", &theme, &idx, &IconSet::default());
    assert!(spans
        .first()
        .map(|s| s.content.starts_with('│'))
        .unwrap_or(false));
    assert!(
        spans.iter().any(|s| s.content.contains('☐')),
        "expected ☐ checkbox span, got {spans:#?}",
    );
    // The literal `> ` must NOT survive to the body — split_block_prefixes
    // ate both markers, the inline tokenizer sees `ship it` only.
    assert!(
        !spans.iter().any(|s| s.content.contains('>')),
        "expected no literal `>` in the body, got {spans:#?}",
    );
}

#[test]
fn split_block_prefixes_recognises_both_orders() {
    let todo = Some(TodoState::Todo);
    let doing = Some(TodoState::Doing);
    let done = Some(TodoState::Done);
    assert_eq!(split_block_prefixes("> TODO foo"), (todo, true, "foo"));
    assert_eq!(split_block_prefixes("TODO > foo"), (todo, true, "foo"));
    assert_eq!(split_block_prefixes("DOING > foo"), (doing, true, "foo"));
    assert_eq!(split_block_prefixes("> DOING foo"), (doing, true, "foo"));
    assert_eq!(split_block_prefixes("DONE > foo"), (done, true, "foo"));
    assert_eq!(split_block_prefixes("> DONE foo"), (done, true, "foo"));
    assert_eq!(split_block_prefixes("> foo"), (None, true, "foo"));
    assert_eq!(split_block_prefixes("TODO foo"), (todo, false, "foo"));
    assert_eq!(split_block_prefixes("DOING foo"), (doing, false, "foo"));
    // The checkbox spelling reads the same (issue #230).
    assert_eq!(split_block_prefixes("> [ ] foo"), (todo, true, "foo"));
    assert_eq!(split_block_prefixes("[x] foo"), (done, false, "foo"));
    assert_eq!(split_block_prefixes("foo"), (None, false, "foo"));
    // Nested `>>` keeps inner `>` in body — no double-strip.
    assert_eq!(split_block_prefixes("> > foo"), (None, true, "> foo"));
}

/// An image embed renders as a placeholder in pretty mode (the
/// terminal can't paint pixels) but survives verbatim in the
/// cursor-bearing raw render so column-to-byte alignment holds.
#[test]
fn image_pretty_shows_glyph_raw_keeps_source() {
    let theme = default_theme();
    let idx = empty_index();

    // Image extension → 🖼 placeholder in the pretty render.
    let pretty =
        render_pretty_block_text("![cover](assets/x.png)", &theme, &idx, &IconSet::default());
    assert!(
        pretty.iter().any(|s| s.content.contains('🖼')),
        "expected 🖼 placeholder for an image asset, got {pretty:#?}",
    );

    // Non-image extension → 📄 generic-file placeholder.
    let pretty_doc =
        render_pretty_block_text("![doc](assets/x.pdf)", &theme, &idx, &IconSet::default());
    assert!(
        pretty_doc.iter().any(|s| s.content.contains('📄')),
        "expected 📄 placeholder for a non-image asset, got {pretty_doc:#?}",
    );

    // Cursor-bearing render keeps the raw `![alt](url)` delimiters so
    // the visible cursor stays aligned with the source bytes.
    let raw = highlight_inline("![cover](assets/x.png)", &theme);
    let joined: String = raw.iter().map(|s| s.content.as_ref()).collect();
    assert_eq!(
        joined, "![cover](assets/x.png)",
        "raw render must reproduce the source verbatim, got {joined:?}",
    );
}

/// Plain (non-quoted) text must not get a leading bar.
#[test]
fn pretty_render_skips_bar_for_plain_text() {
    let theme = default_theme();
    let idx = empty_index();
    let spans = render_pretty_block_text("plain body", &theme, &idx, &IconSet::default());
    assert!(
        !spans
            .first()
            .map(|s| s.content.starts_with('│'))
            .unwrap_or(false),
        "plain block must not lead with the quote bar, got {spans:#?}",
    );
}

#[test]
fn pretty_render_strips_the_heading_marker_and_styles_by_level() {
    let theme = default_theme();
    let idx = empty_index();
    for level in 1..=6u8 {
        let text = format!("{} Title", "#".repeat(level.into()));
        let spans = render_pretty_block_text(&text, &theme, &idx, &IconSet::default());
        assert_eq!(spans.len(), 1, "{text}: {spans:#?}");
        assert_eq!(spans[0].content, "Title");
        assert_eq!(spans[0].style, theme.heading_level(level));
    }
}

#[test]
fn pretty_render_keeps_non_headings_verbatim() {
    let theme = default_theme();
    let idx = empty_index();
    for text in ["#", "####### foo"] {
        let spans = render_pretty_block_text(text, &theme, &idx, &IconSet::default());
        let joined: String = spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(joined, text);
    }
    let spans = render_pretty_block_text("#tag", &theme, &idx, &IconSet::default());
    assert_eq!(spans[0].content, "#tag");
    assert_eq!(spans[0].style, theme.tag_link);
}

#[test]
fn heading_keeps_the_colours_of_inline_tokens() {
    let theme = crate::theme::by_name("dracula").expect("built-in preset");
    let idx = empty_index();
    let spans =
        render_pretty_block_text("# see [[page]] #tag `x`", &theme, &idx, &IconSet::default());
    let base = theme.heading_level(1);
    for (content, own) in [
        ("page", theme.ref_link),
        ("#tag", theme.tag_link),
        ("x", theme.code),
    ] {
        let span = spans
            .iter()
            .find(|s| s.content == content)
            .unwrap_or_else(|| panic!("no {content} span in {spans:#?}"));
        assert_eq!(span.style, base.patch(own));
    }
}

#[test]
fn heading_composes_with_quote_and_todo() {
    let theme = default_theme();
    let idx = empty_index();
    for text in ["> # Title", "TODO # Title", "TODO > # Title"] {
        let spans = render_pretty_block_text(text, &theme, &idx, &IconSet::default());
        assert!(
            !spans.iter().any(|s| s.content.contains(['#', '>'])),
            "{text}: {spans:#?}",
        );
        let title = spans.last().expect("title span");
        assert_eq!(title.content, "Title");
        assert_eq!(title.style, theme.heading_level(1));
        // Neither the quote bar nor the checkbox takes the heading style.
        assert!(spans[..spans.len() - 1]
            .iter()
            .all(|s| s.style == theme.dim || s.style == theme.todo_open));
    }
}

#[test]
fn done_heading_is_still_struck_through() {
    let theme = default_theme();
    let idx = empty_index();
    let spans = render_pretty_block_text("DONE # Title", &theme, &idx, &IconSet::default());
    let title = spans.last().expect("title span");
    assert_eq!(title.content, "Title");
    assert_eq!(
        title.style,
        theme.heading_level(1).patch(theme.todo_done_body)
    );
}

#[test]
fn raw_render_keeps_the_heading_marker() {
    let raw = highlight_inline("## a **b** #tag", &default_theme());
    let joined: String = raw.iter().map(|s| s.content.as_ref()).collect();
    assert_eq!(joined, "## a **b** #tag");
}
