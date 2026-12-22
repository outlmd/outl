//! `==highlight==` inline token — the on-disk form of Roam's
//! `^^highlight^^` after import. Pins tokenization, source round-trip,
//! and the "don't swallow a comparison operator" guard.

use outl_md::inline::{inline_to_source, tokenize, InlineTok};

#[test]
fn highlight_tokenizes() {
    let toks = tokenize("mark ==this== well");
    assert!(
        toks.iter()
            .any(|t| matches!(t, InlineTok::Highlight { .. })),
        "expected a Highlight token, got {toks:?}"
    );
}

#[test]
fn highlight_round_trips_to_source() {
    // render(parse(x)) preserves the `==…==` marker verbatim.
    let src = "a ==foo bar== b";
    assert_eq!(inline_to_source(&tokenize(src)), src);
}

#[test]
fn highlight_nests_a_ref() {
    // The inner span is re-tokenized, so `[[page]]` inside a highlight
    // stays a page ref instead of flattening to text.
    let toks = tokenize("==see [[buser]]==");
    let inner = toks
        .iter()
        .find_map(|t| match t {
            InlineTok::Highlight { inner } => Some(inner),
            _ => None,
        })
        .expect("one highlight");
    assert!(inner.iter().any(|t| matches!(t, InlineTok::PageRef { .. })));
}

#[test]
fn comparison_operator_is_not_a_highlight() {
    // `count == total == 0` — the spaces around `==` keep it out of the
    // highlight matcher (unlike `~~strike~~`, which has no such rule).
    let toks = tokenize("count == total == 0");
    assert!(
        !toks
            .iter()
            .any(|t| matches!(t, InlineTok::Highlight { .. })),
        "spaced `==` must stay plain, got {toks:?}"
    );
}

#[test]
fn empty_highlight_stays_plain() {
    let toks = tokenize("==== nope");
    assert!(!toks
        .iter()
        .any(|t| matches!(t, InlineTok::Highlight { .. })));
}

#[test]
fn multiline_highlight_tokenizes() {
    let toks = tokenize("==line one\nline two==");
    assert_eq!(
        toks,
        vec![InlineTok::Highlight {
            inner: vec![InlineTok::Plain("line one\nline two")]
        }]
    );
}

#[test]
fn multiline_highlight_round_trips_to_source() {
    let src = "a ==one\ntwo== b";
    assert_eq!(inline_to_source(&tokenize(src)), src);
}

#[test]
fn multiline_highlight_nests_ref_and_bold() {
    let toks = tokenize("==see [[page]]\nand **bold**==");
    let inner = toks
        .iter()
        .find_map(|t| match t {
            InlineTok::Highlight { inner } => Some(inner),
            _ => None,
        })
        .expect("one highlight");
    assert!(inner.iter().any(|t| matches!(t, InlineTok::PageRef { .. })));
    assert!(inner.iter().any(|t| matches!(t, InlineTok::Bold { .. })));
}

#[test]
fn leading_or_trailing_whitespace_is_not_a_highlight() {
    for src in ["==\nx==", "==x\n==", "==\tx==", "count ==\ntotal == 0"] {
        let toks = tokenize(src);
        assert!(
            !toks
                .iter()
                .any(|t| matches!(t, InlineTok::Highlight { .. })),
            "{src:?} must stay plain, got {toks:?}"
        );
    }
}

#[test]
fn multiline_highlight_plain_text() {
    assert_eq!(outl_md::plain_text("==a\nb=="), "a b");
}

#[test]
fn multiline_highlight_tokenize_owned() {
    let toks = outl_md::tokenize_owned("==a\nb==");
    assert_eq!(toks.len(), 1);
    assert!(format!("{toks:?}").contains("a\\nb"), "{toks:?}");
}

#[test]
fn highlight_composes_with_other_markers() {
    // Pins the matcher order in `match_one`: bold/strike win over
    // highlight when they wrap it, and a link swallows a `==…==` in its
    // anchor. All must round-trip so a reorder can't silently break them.
    for src in ["**==x==**", "~~==x==~~", "[==x==](url)"] {
        assert_eq!(
            inline_to_source(&tokenize(src)),
            src,
            "{src} must round-trip"
        );
    }
    // Bold wrapping a highlight keeps the highlight as a real inner token.
    let toks = tokenize("**==x==**");
    let bold_inner = toks
        .iter()
        .find_map(|t| match t {
            InlineTok::Bold { inner } => Some(inner),
            _ => None,
        })
        .expect("one bold");
    assert!(bold_inner
        .iter()
        .any(|t| matches!(t, InlineTok::Highlight { .. })));
}

#[test]
fn multibyte_inner_round_trips() {
    // The matcher works on byte offsets, so multi-byte inner content
    // must survive intact (issue #52 acceptance).
    for src in ["==café==", "==日本語==", "==🔥 urgent=="] {
        let toks = tokenize(src);
        assert!(
            toks.iter()
                .any(|t| matches!(t, InlineTok::Highlight { .. })),
            "{src} should tokenize as a highlight"
        );
        assert_eq!(inline_to_source(&toks), src, "{src} should round-trip");
    }
}
