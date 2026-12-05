//! Tests for `outl_md::search`, the single owner of "does this text match a
//! search query, and how well".
//! `tests/fixtures/search_cases.json` is shared with `@outl/shared/search`.

use std::borrow::Cow;

use outl_md::search::{fold, rank_pages, PageNamed, PageNames, Rank, SearchQuery, Tier};
use proptest::prelude::*;
use serde::Deserialize;

#[derive(Deserialize)]
struct Cases {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    query: String,
    haystacks: Vec<String>,
    matches: bool,
    tier: Option<String>,
}

fn tier_name(t: Tier) -> &'static str {
    match t {
        Tier::Exact => "exact",
        Tier::Prefix => "prefix",
        Tier::Contains => "contains",
        Tier::Scattered => "scattered",
    }
}

#[test]
fn search_cases_fixture() {
    let raw = include_str!("fixtures/search_cases.json");
    let cases: Cases = serde_json::from_str(raw).expect("search_cases.json parses");
    for c in cases.cases {
        let folded: Vec<Cow<str>> = c.haystacks.iter().map(|h| fold(h)).collect();
        let refs: Vec<&str> = folded.iter().map(|f| f.as_ref()).collect();
        let Some(q) = SearchQuery::new(&c.query) else {
            assert!(!c.matches, "case {:?}: blank query cannot match", c.name);
            assert!(c.tier.is_none(), "case {:?}", c.name);
            continue;
        };
        let got = q.rank_any(&refs).map(|r| tier_name(r.tier));
        assert_eq!(got, c.tier.as_deref(), "case {:?}: tier", c.name);
        if let [one] = refs.as_slice() {
            let single = q.rank(one).map(|r| tier_name(r.tier));
            assert_eq!(single, got, "case {:?}: rank vs rank_any", c.name);
        }
        assert_eq!(
            q.matches_any(&refs),
            c.matches,
            "case {:?}: matches",
            c.name
        );
    }
}

#[test]
fn new_is_none_for_blank_queries() {
    for raw in ["", "  ", "\t\n"] {
        assert!(SearchQuery::new(raw).is_none(), "{raw:?}");
    }
}

#[test]
fn terms_are_folded_and_split_on_whitespace() {
    let q = SearchQuery::new("  TermA\tTERMB  termc ").expect("query");
    assert!(q.matches("termc termb terma"));
    assert!(!q.matches("terma termb"));
    // Unicode whitespace splits too: NBSP is a separator, not part of a term.
    let nbsp = SearchQuery::new("terma\u{a0}termb").expect("query");
    assert!(nbsp.matches(&fold("TermB TermA")));
    // The phrase is the words joined by single spaces.
    assert_eq!(
        q.rank("terma termb termc").map(|r| r.tier),
        Some(Tier::Exact)
    );
}

#[test]
fn repeated_terms_are_deduped_in_user_order() {
    let q = SearchQuery::new("b a B").expect("query");
    assert!(q.matches("a b"));
    assert_eq!(q.rank("a b").map(|r| r.tier), Some(Tier::Scattered));
    assert_eq!(q.rank("x b a b").map(|r| r.tier), Some(Tier::Contains));
}

#[test]
fn repeated_terms_rank_by_the_phrase_not_the_lone_term() {
    let q = SearchQuery::new("foo foo").expect("query");
    assert_eq!(q.rank("foo bar").map(|r| r.tier), Some(Tier::Scattered));
    assert_eq!(q.rank("x foo").map(|r| r.tier), Some(Tier::Scattered));
    assert_eq!(q.rank("foo foo").map(|r| r.tier), Some(Tier::Exact));
}

#[test]
fn fold_borrows_already_folded_text() {
    assert!(matches!(fold("abc"), Cow::Borrowed(_)));
    assert!(matches!(fold("my-page-2024"), Cow::Borrowed(_)));
    assert!(matches!(fold("Abc"), Cow::Owned(_)));
}

proptest! {
    #[test]
    fn fold_agrees_with_to_lowercase(s in "\\PC*", m in "[A-Za-z\u{3a3}\u{130}\u{df} ]*") {
        prop_assert_eq!(fold(&s).into_owned(), s.to_lowercase());
        prop_assert_eq!(fold(&m).into_owned(), m.to_lowercase());
    }
}

#[test]
fn full_phrase_outranks_scattered() {
    let q = SearchQuery::new("alpha beta").expect("query");
    let whole = q.rank("alpha beta gamma").expect("hit");
    let scattered = q.rank("beta x alpha").expect("hit");
    assert!(whole < scattered);
}

#[test]
fn tiers_order_exact_prefix_contains_scattered() {
    let q = SearchQuery::new("ab cd").expect("query");
    let exact = q.rank("ab cd").expect("exact");
    let prefix = q.rank("ab cd x").expect("prefix");
    let contains = q.rank("x ab cd").expect("contains");
    let scattered = q.rank("cd x ab").expect("scattered");
    assert_eq!(
        [exact.tier, prefix.tier, contains.tier, scattered.tier],
        [Tier::Exact, Tier::Prefix, Tier::Contains, Tier::Scattered]
    );
    assert!(exact < prefix && prefix < contains && contains < scattered);
    assert_eq!(
        contains,
        Rank {
            tier: Tier::Contains,
            pos: 2
        }
    );
}

#[test]
fn a_missing_term_is_no_match() {
    let q = SearchQuery::new("alpha zzz").expect("query");
    assert!(q.rank("alpha beta").is_none());
    assert!(!q.matches("alpha beta"));
    assert!(q.rank_any(&["alpha", "beta"]).is_none());
}

struct P {
    title: String,
    slug: String,
    aliases: Vec<String>,
}

impl P {
    fn new(title: &str, slug: &str, aliases: &[&str]) -> Self {
        Self {
            title: title.into(),
            slug: slug.into(),
            aliases: aliases.iter().map(|a| (*a).into()).collect(),
        }
    }
}

impl PageNamed for P {
    fn page_names(&self) -> PageNames<'_> {
        PageNames {
            title: &self.title,
            slug: &self.slug,
            aliases: &self.aliases,
        }
    }
}

fn slugs(v: &[P]) -> Vec<&str> {
    v.iter().map(|p| p.slug.as_str()).collect()
}

#[test]
fn rank_pages_puts_the_exact_title_first() {
    let pages = vec![
        P::new("TermC notes TermA", "b", &[]),
        P::new("Other", "c", &[]),
        P::new("TermA TermB TermC", "a", &[]),
    ];
    let q = SearchQuery::new("terma termb termc").expect("query");
    let out = rank_pages(pages, &q, 25);
    assert_eq!(slugs(&out), ["a"]);

    let q = SearchQuery::new("terma termc").expect("query");
    let pages = vec![
        P::new("TermC notes TermA", "b", &[]),
        P::new("TermA TermB TermC", "a", &[]),
    ];
    assert_eq!(slugs(&rank_pages(pages, &q, 25)), ["a", "b"]);
}

#[test]
fn rank_pages_matches_terms_in_any_order_across_title_slug_and_aliases() {
    let pages = vec![
        P::new("Trip 2024", "trip-2024", &["NYC"]),
        P::new("Nope", "nope", &[]),
    ];
    let q = SearchQuery::new("2024 nyc").expect("query");
    assert_eq!(slugs(&rank_pages(pages, &q, 25)), ["trip-2024"]);
}

#[test]
fn rank_pages_breaks_ties_case_insensitively() {
    let pages = vec![P::new("Zebra pad", "z", &[]), P::new("apple pad", "a", &[])];
    let q = SearchQuery::new("pad").expect("query");
    assert_eq!(slugs(&rank_pages(pages, &q, 25)), ["a", "z"]);
}

#[test]
fn rank_pages_caps_at_limit() {
    let pages: Vec<P> = (0..40)
        .map(|i| P::new(&format!("note {i:02}"), &format!("s{i:02}"), &[]))
        .collect();
    let q = SearchQuery::new("note").expect("query");
    assert_eq!(rank_pages(pages, &q, 25).len(), 25);
}

/// Verbatim scorer of `outl_actions::person::search_persons` before #639.
fn legacy(pages: &[P], q: &str) -> Vec<String> {
    let mut scored: Vec<(u8, &P)> = pages
        .iter()
        .filter_map(|p| {
            let title = p.title.to_lowercase();
            let slug = p.slug.to_lowercase();
            let names = std::iter::once(title)
                .chain(std::iter::once(slug))
                .chain(p.aliases.iter().map(|a| a.to_lowercase()));
            let score = names.fold(3u8, |best, n| {
                let s = if n == q {
                    0
                } else if n.starts_with(q) {
                    1
                } else if n.contains(q) {
                    2
                } else {
                    3
                };
                best.min(s)
            });
            if score == 3 {
                return None;
            }
            Some((score, p))
        })
        .collect();
    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.title.cmp(&b.1.title)));
    scored
        .into_iter()
        .map(|(_, p)| p.slug.clone())
        .take(25)
        .collect()
}

proptest! {
    #[test]
    fn single_term_rank_pages_matches_the_legacy_ladder(
        entries in prop::collection::btree_map(
            "[a-c]{1,4}",
            ("[a-c ]{0,5}", prop::collection::vec("[a-c]{0,4}", 0..3)),
            0..12,
        ),
        term in "[a-c]{1,2}",
    ) {
        let pages: Vec<P> = entries
            .iter()
            .map(|(slug, (title, aliases))| P {
                title: title.clone(),
                slug: slug.clone(),
                aliases: aliases.clone(),
            })
            .collect::<Vec<_>>();
        let expected = legacy(&pages, &term);
        let q = SearchQuery::new(&term).expect("query");
        let got: Vec<String> = rank_pages(pages.iter(), &q, 25).into_iter().map(|p| p.slug.clone()).collect();
        prop_assert_eq!(got, expected);
    }
}
