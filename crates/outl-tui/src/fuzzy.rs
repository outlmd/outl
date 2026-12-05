//! Simple fuzzy matcher — `query` chars match in order, prefer
//! consecutive runs and word-boundary hits. Used by the quick switcher
//! and the universal search popup.
//!
//! A multi-word query is scored per word: every word must fuzzy-match,
//! in any order, and the words may be spread across several names (a
//! title and an alias). The whole query matched in order ranks above
//! words matched out of order.
//!
//! Not a battle-hardened fzf clone — but enough for "type a few letters,
//! find a page by title or filename." Returns a score where higher is
//! better.
//!
//! No dependency added: the algorithm is a 50-line linear scan.

/// Per-match score modifiers. Tuned by feel.
const SCORE_CONSECUTIVE: i32 = 30;
const SCORE_WORD_START: i32 = 60;
const SCORE_CAMEL_BOUNDARY: i32 = 40;
const SCORE_BASE_MATCH: i32 = 10;
const SCORE_LEADING_PENALTY: i32 = -3;
const SCORE_GAP_PENALTY: i32 = -1;
/// Tier offset for a whole-query match. It must beat any per-word sum,
/// which grows with the number of words, so the same words matched out
/// of order never outrank the whole query matched in order.
const SCORE_WHOLE_QUERY: i32 = 100_000;

/// Subsequence match of `q_chars` against `haystack`, case-insensitively
/// and in order, streamed so a candidate costs no allocation. `None` on a
/// miss; an empty query matches everything with a flat score so the
/// original order survives.
fn match_chars(q_chars: &[char], haystack: &str) -> Option<i32> {
    if q_chars.is_empty() {
        return Some(1);
    }

    let mut score = 0i32;
    let mut q_idx = 0usize;
    let mut last_match: Option<usize> = None;
    let mut prev_char: Option<char> = None;

    for (i, hc) in haystack.chars().enumerate() {
        let prev = prev_char.replace(hc);
        if q_idx >= q_chars.len() {
            break;
        }
        let qc = q_chars[q_idx];
        if outl_md::find::char_eq_ci(hc, qc) {
            score += SCORE_BASE_MATCH;
            // Bonuses.
            if i == 0 {
                score += SCORE_WORD_START;
            } else if let Some(prev_char) = prev.as_ref() {
                // Treat `_` and `/` as identifier-internal: they don't
                // create a word boundary. Without this, fuzzy match
                // scores spike inside path-like or snake_case
                // identifiers in ways users find counter-intuitive.
                let is_word_boundary =
                    !prev_char.is_alphanumeric() && *prev_char != '/' && *prev_char != '_';
                let is_camel = prev_char.is_lowercase() && hc.is_uppercase();
                if is_word_boundary {
                    score += SCORE_WORD_START;
                } else if is_camel {
                    score += SCORE_CAMEL_BOUNDARY;
                }
            }
            if let Some(last) = last_match {
                if i == last + 1 {
                    score += SCORE_CONSECUTIVE;
                } else {
                    // Gap penalty proportional to skip distance, capped.
                    let gap = ((i - last - 1) as i32).min(10);
                    score += SCORE_GAP_PENALTY * gap;
                }
            } else {
                // Leading gap from start to first match.
                score += SCORE_LEADING_PENALTY * (i as i32).min(15);
            }
            last_match = Some(i);
            q_idx += 1;
        }
    }

    (q_idx == q_chars.len()).then_some(score)
}

/// A query parsed once: its chars and where each word sits. A caller
/// scoring many candidates builds this one time per keystroke instead of
/// re-splitting the query per candidate (invariant 15).
pub struct FuzzyQuery {
    chars: Vec<char>,
    terms: Vec<std::ops::Range<usize>>,
}

impl FuzzyQuery {
    /// Split `query` into words once. Surrounding whitespace is dropped, so
    /// a stray space is never a char the name must contain.
    pub fn new(query: &str) -> Self {
        let chars: Vec<char> = query.trim().chars().collect();
        let mut terms = Vec::new();
        let mut start: Option<usize> = None;
        for (i, c) in chars.iter().enumerate() {
            match (c.is_whitespace(), start) {
                (false, None) => start = Some(i),
                (true, Some(s)) => {
                    terms.push(s..i);
                    start = None;
                }
                _ => {}
            }
        }
        if let Some(s) = start {
            terms.push(s..chars.len());
        }
        Self { chars, terms }
    }

    /// Score against several names of one item (title, slug, aliases).
    /// A single word scores as the best name. With several words each one
    /// takes its best name, so `nyc 2024` finds the page titled
    /// "Trip 2024" with the alias "NYC". Words are matched before the
    /// whole query so a miss stops at the first absent word.
    pub fn score<'a>(&self, names: impl IntoIterator<Item = &'a str> + Clone) -> Option<i32> {
        if self.terms.len() <= 1 {
            return best_of(&self.chars, names);
        }
        let sum = self
            .terms
            .iter()
            .map(|t| best_of(&self.chars[t.clone()], names.clone()))
            .sum::<Option<i32>>()?;
        Some(match best_of(&self.chars, names) {
            Some(whole) => whole + SCORE_WHOLE_QUERY,
            None => sum,
        })
    }
}

fn best_of<'a>(needle: &[char], names: impl IntoIterator<Item = &'a str>) -> Option<i32> {
    names
        .into_iter()
        .filter_map(|h| match_chars(needle, h))
        .max()
}

/// Best score across a page's names: its primary display name plus any
/// `alias::` alternatives (issue #302). Aliases score beside the title
/// so `NYC` finds "New York" in every candidate list.
pub fn best_score(query: &FuzzyQuery, primary: &str, aliases: &[String]) -> Option<i32> {
    query.score(std::iter::once(primary).chain(aliases.iter().map(String::as_str)))
}

/// The best 8 names among `pages`, ranked by [`best_score`] (aliases
/// included), ties broken by name. `name` picks the display field
/// (title or slug); the query is parsed once for the whole list.
pub fn top_page_names<'a>(
    query: &str,
    pages: impl Iterator<Item = &'a outl_md::index::PageEntry>,
    name: impl Fn(&'a outl_md::index::PageEntry) -> &'a str,
) -> Vec<String> {
    let fq = FuzzyQuery::new(query);
    let mut scored: Vec<(i32, &str)> = pages
        .filter_map(|p| best_score(&fq, name(p), &p.aliases).map(|s| (s, name(p))))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
    scored
        .into_iter()
        .take(8)
        .map(|(_, n)| n.to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fuzzy_score(query: &str, haystack: &str) -> Option<i32> {
        FuzzyQuery::new(query).score([haystack])
    }

    #[test]
    fn empty_query_matches_everything() {
        assert!(fuzzy_score("", "any").is_some());
        assert!(fuzzy_score("", "").is_some());
    }

    #[test]
    fn miss_returns_none() {
        assert!(fuzzy_score("xyz", "hello").is_none());
        // Order matters.
        assert!(fuzzy_score("ba", "abc").is_none());
    }

    #[test]
    fn exact_prefix_scores_well() {
        let a = fuzzy_score("foo", "foobar").unwrap();
        let b = fuzzy_score("foo", "barfoobaz").unwrap();
        assert!(a > b, "prefix at position 0 should outscore mid-string");
    }

    #[test]
    fn word_boundaries_beat_letters_in_middle() {
        // The second `s` in "ws-app" sits at the start of a word
        // (the `s` after `-`), so it earns a fresh word-start bonus.
        // The `s` in "wxyzs" is buried mid-token.
        let a = fuzzy_score("ws", "ws-app").unwrap();
        let b = fuzzy_score("ws", "wxyzs").unwrap();
        assert!(a > b, "ws-app ({a}) should outscore wxyzs ({b})");
    }

    #[test]
    fn consecutive_run_beats_scattered() {
        let a = fuzzy_score("foo", "myfoo").unwrap();
        let b = fuzzy_score("foo", "f___o____o").unwrap();
        assert!(a > b);
    }

    #[test]
    fn case_insensitive() {
        assert!(fuzzy_score("Foo", "foobar").is_some());
        assert!(fuzzy_score("foo", "FooBar").is_some());
    }

    #[test]
    fn ranking_a_list_works_as_expected() {
        let haystacks = ["readme", "release-notes", "meals", "remember"];
        let mut scored: Vec<_> = haystacks
            .iter()
            .filter_map(|h| fuzzy_score("re", h).map(|s| (s, *h)))
            .collect();
        scored.sort_by_key(|b| std::cmp::Reverse(b.0));
        // The two that *start* with "re" should rank above "meals" / "remember".
        let top_two: Vec<&str> = scored.iter().take(2).map(|(_, h)| *h).collect();
        assert!(top_two.contains(&"readme"));
        assert!(top_two.contains(&"release-notes"));
    }

    #[test]
    fn words_match_in_any_order() {
        assert!(fuzzy_score("termc terma", "TermA TermB TermC").is_some());
    }

    #[test]
    fn an_omitted_word_still_matches() {
        assert!(fuzzy_score("terma termc", "TermA TermB TermC").is_some());
    }

    #[test]
    fn every_word_must_match() {
        assert!(fuzzy_score("terma termd", "TermA TermB TermC").is_none());
    }

    #[test]
    fn the_whole_query_outranks_reordered_words() {
        let whole = fuzzy_score("alpha beta", "Alpha Beta").unwrap();
        let reordered = fuzzy_score("alpha beta", "Beta Alpha Gamma").unwrap();
        assert!(whole > reordered, "{whole} vs {reordered}");
    }

    #[test]
    fn the_whole_query_is_a_tier_not_a_bonus() {
        // Many long words: the per-word sum is large, still below the tier.
        let q = "alphabet bravoish charlie delta";
        let scattered = fuzzy_score(q, "delta charlie bravoish alphabet").unwrap();
        let whole = fuzzy_score(q, "x alphabet bravoish charlie delta").unwrap();
        assert!(whole > scattered, "{whole} vs {scattered}");
    }

    #[test]
    fn an_uppercase_query_matches_lowercase_text() {
        assert!(fuzzy_score("TERMA", "terma").is_some());
    }

    #[test]
    fn words_may_come_from_different_names() {
        let aliases = vec!["NYC".to_string()];
        let q = |s| FuzzyQuery::new(s);
        assert!(best_score(&q("nyc 2024"), "Trip 2024", &aliases).is_some());
        assert!(best_score(&q("nyc 2025"), "Trip 2024", &aliases).is_none());
    }

    #[test]
    fn a_single_word_scores_exactly_as_before() {
        for (q, h) in [
            ("foo", "foobar"),
            ("ws", "ws-app"),
            ("hl", "hello"),
            ("xyz", "hello"),
            ("", "any"),
            ("FOO", "FooBar"),
        ] {
            let chars: Vec<char> = q.chars().collect();
            assert_eq!(fuzzy_score(q, h), match_chars(&chars, h), "{q} vs {h}");
        }
    }

    #[test]
    fn a_prepared_query_scores_like_the_one_shot_form() {
        let names = ["Trip 2024", "NYC", "new-york"];
        for q in [
            "",
            "nyc",
            "nyc 2024",
            "2024  trip",
            " york ",
            "zzz",
            "nyc zzz",
        ] {
            let prepared = FuzzyQuery::new(q);
            assert_eq!(
                prepared.score(names),
                FuzzyQuery::new(q).score(names),
                "{q:?}"
            );
            assert_eq!(
                prepared.score(names[..1].iter().copied()),
                fuzzy_score(q, names[0]),
                "{q:?}"
            );
        }
    }

    #[test]
    fn surrounding_whitespace_does_not_change_the_score() {
        assert_eq!(
            fuzzy_score("deploy ", "Deploy"),
            fuzzy_score("deploy", "Deploy")
        );
        assert!(fuzzy_score("deploy ", "Deploy").is_some());
        for q in [" nyc", "nyc ", "  nyc  "] {
            assert_eq!(fuzzy_score(q, "NYC"), fuzzy_score("nyc", "NYC"), "{q:?}");
            assert!(fuzzy_score(q, "NYC").is_some(), "{q:?}");
        }
    }

    #[test]
    fn a_padded_multi_word_query_keeps_the_whole_query_tier() {
        let padded = fuzzy_score("trip 2024 ", "Trip 2024");
        assert_eq!(padded, fuzzy_score("trip 2024", "Trip 2024"));
        assert!(padded.unwrap() >= SCORE_WHOLE_QUERY);
    }

    #[test]
    fn a_whitespace_only_query_is_the_empty_query() {
        for q in ["   ", "\t", " \t "] {
            assert_eq!(fuzzy_score(q, "any"), fuzzy_score("", "any"), "{q:?}");
            assert_eq!(fuzzy_score(q, ""), fuzzy_score("", ""), "{q:?}");
        }
    }
}
