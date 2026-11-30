//! Pins `outl_md::link_paste` to `link-paste-cases.json`, the fixture the
//! TypeScript mirror in `@outl/shared/paste/link` reads too.

use outl_md::inline::{tokenize, InlineTok};
use outl_md::link_over_selection;
use serde::Deserialize;

#[derive(Deserialize)]
struct Fixture {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    why: String,
    before: String,
    selected: String,
    after: String,
    clipboard: String,
    replacement: Option<String>,
}

fn fixture() -> Fixture {
    let raw = include_str!("link-paste-cases.json");
    serde_json::from_str(raw).expect("link-paste-cases.json parses")
}

/// Every `Link` in document order, descending into emphasis tokens.
fn links<'a>(toks: &[InlineTok<'a>], out: &mut Vec<(&'a str, &'a str)>) {
    for t in toks {
        match t {
            InlineTok::Link { text, url } => out.push((text, url)),
            InlineTok::Bold { inner }
            | InlineTok::Italic { inner, .. }
            | InlineTok::Strike { inner }
            | InlineTok::Highlight { inner } => links(inner, out),
            _ => {}
        }
    }
}

/// Debug form of every leaf that is neither plain text nor a link.
fn other_leaves(toks: &[InlineTok<'_>], out: &mut Vec<String>) {
    for t in toks {
        match t {
            InlineTok::Plain(_) | InlineTok::Link { .. } => {}
            InlineTok::Bold { inner }
            | InlineTok::Italic { inner, .. }
            | InlineTok::Strike { inner }
            | InlineTok::Highlight { inner } => {
                out.push(format!("{:?}", std::mem::discriminant(t)));
                other_leaves(inner, out);
            }
            other => out.push(format!("{other:?}")),
        }
    }
}

#[test]
fn fixture_is_not_shrunk() {
    assert!(fixture().cases.len() >= 40, "fixture lost cases");
}

#[test]
fn every_case_matches() {
    for c in fixture().cases {
        let got = link_over_selection(&c.before, &c.selected, &c.after, &c.clipboard);
        assert_eq!(got, c.replacement, "{}", c.why);
    }
}

#[test]
fn replacement_tokenizes_as_exactly_one_new_link() {
    let mut checked = 0;
    for c in fixture().cases {
        let Some(r) = c.replacement else { continue };
        checked += 1;
        let baseline = format!("{}{}{}", c.before, c.selected, c.after);
        let result = format!("{}{}{}", c.before, r, c.after);
        let (base_toks, new_toks) = (tokenize(&baseline), tokenize(&result));

        let (mut base_links, mut new_links) = (Vec::new(), Vec::new());
        links(&base_toks, &mut base_links);
        links(&new_toks, &mut new_links);

        let core = c.selected.trim_matches(char::is_whitespace);
        let url = r
            .trim_matches(char::is_whitespace)
            .strip_prefix('[')
            .and_then(|s| s.strip_prefix(core))
            .and_then(|s| s.strip_prefix("]("))
            .and_then(|s| s.strip_suffix(')'))
            .unwrap_or_else(|| panic!("{}: unexpected shape {r:?}", c.why));

        let pos = new_links
            .iter()
            .position(|l| *l == (core, url))
            .unwrap_or_else(|| panic!("{}: new link missing in {new_links:?}", c.why));
        new_links.remove(pos);
        assert_eq!(new_links, base_links, "{}: other links changed", c.why);

        let (mut base_other, mut new_other) = (Vec::new(), Vec::new());
        other_leaves(&base_toks, &mut base_other);
        other_leaves(&new_toks, &mut new_other);
        assert_eq!(new_other, base_other, "{}: other tokens changed", c.why);
    }
    assert!(checked >= 20, "too few accepting cases: {checked}");
}
