//! Pins how a URL typed as plain text tokenizes, against
//! `bare-url-cases.json`, the fixture `@outl/shared`'s renderer test
//! reads too.

use outl_md::inline::{inline_to_source, link_at_cursor, tokenize, tokenize_owned, InlineToken};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Fixture {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    why: String,
    text: String,
    tokens: Value,
    links: Vec<String>,
}

fn fixture() -> Fixture {
    let raw = include_str!("bare-url-cases.json");
    serde_json::from_str(raw).expect("bare-url-cases.json parses")
}

/// Every link href in document order, descending into emphasis.
fn hrefs(toks: &[InlineToken], out: &mut Vec<String>) {
    for t in toks {
        match t {
            InlineToken::Link { href, .. } => out.push(href.clone()),
            InlineToken::Bold { inner }
            | InlineToken::Italic { inner }
            | InlineToken::Strike { inner }
            | InlineToken::Highlight { inner } => hrefs(inner, out),
            _ => {}
        }
    }
}

#[test]
fn the_fixture_is_not_shrunk() {
    assert!(fixture().cases.len() >= 30);
}

#[test]
fn every_case_tokenizes_to_its_wire_form() {
    for c in fixture().cases {
        let toks = tokenize_owned(&c.text);
        let got = serde_json::to_value(&toks).expect("tokens serialize");
        assert_eq!(got, c.tokens, "{}: {:?}", c.why, c.text);
        let mut links = Vec::new();
        hrefs(&toks, &mut links);
        assert_eq!(links, c.links, "{}", c.why);
    }
}

/// The `.md` keeps what the user typed: the tokens re-emit the source
/// byte for byte, so nothing a render does can reach the file.
#[test]
fn every_case_round_trips_to_its_source() {
    for c in fixture().cases {
        assert_eq!(inline_to_source(&tokenize(&c.text)), c.text, "{}", c.why);
    }
}

#[test]
fn a_block_without_a_scheme_has_no_link() {
    let toks = tokenize_owned("plain prose: no link here, see www.x.com");
    assert!(toks.iter().all(|t| !matches!(t, InlineToken::Link { .. })));
}

#[test]
fn the_cursor_opens_a_typed_url_anywhere_on_it() {
    let text = "café 🎉 https://x.com/ação.";
    // Char columns, not bytes: the accent and the emoji are multi-byte.
    let start = "café 🎉 ".chars().count();
    let end = start + "https://x.com/ação".chars().count();
    for col in [start, start + 5, end] {
        assert_eq!(
            link_at_cursor(text, col),
            Some("https://x.com/ação"),
            "col {col}"
        );
    }
    assert_eq!(link_at_cursor(text, start - 2), None);
}

#[test]
fn the_cursor_opens_an_angled_url_from_its_brackets() {
    let text = "see <https://x.com> now";
    assert_eq!(link_at_cursor(text, 4), Some("https://x.com"));
    assert_eq!(link_at_cursor(text, 18), Some("https://x.com"));
    assert_eq!(link_at_cursor(text, 21), None);
}

#[test]
fn the_cursor_opens_a_typed_url_inside_bold() {
    assert_eq!(
        link_at_cursor("**https://x.com**", 5),
        Some("https://x.com")
    );
}

#[test]
fn the_cursor_never_opens_a_url_inside_code() {
    assert_eq!(link_at_cursor("`https://x.com`", 5), None);
}

#[test]
fn a_markdown_link_still_answers_with_its_target() {
    assert_eq!(
        link_at_cursor("[https://a.com](https://b.com)", 3),
        Some("https://b.com")
    );
}

#[test]
fn a_link_inside_a_typed_url_opens_the_url_it_renders_as() {
    let text = "https://example.com/?q=[label](https://other.example)";
    let label = text.find("label").expect("label is in the text");
    assert_eq!(link_at_cursor(text, label), Some(text));
}
