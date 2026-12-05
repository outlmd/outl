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
//! better, plus the byte indices of the matched chars (for highlight).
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

/// Result of a fuzzy match. `score == 0` is the sentinel for "miss".
#[derive(Debug, Clone)]
pub struct FuzzyMatch {
    /// Higher is better.
    pub score: i32,
    /// Char positions inside `haystack` that matched, in order.
    /// Useful for the popup to highlight the matched chars.
    pub indices: Vec<usize>,
}

/// Match `query` against `haystack`, case-insensitively, requiring every
/// query character to appear in order. Returns `None` on a miss.
///
/// Special case: an empty query matches everything with a flat score so
/// the original order survives.
pub fn fuzzy_match(query: &str, haystack: &str) -> Option<FuzzyMatch> {
    let q: Vec<char> = query.chars().collect();
    match_chars(&q, haystack)
}

/// Subsequence match of `q_chars` against `haystack`, streamed so a
/// candidate costs no allocation beyond the match itself.
fn match_chars(q_chars: &[char], haystack: &str) -> Option<FuzzyMatch> {
    if q_chars.is_empty() {
        return Some(FuzzyMatch {
            score: 1,
            indices: Vec::new(),
        });
    }

    let mut indices = Vec::with_capacity(q_chars.len());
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
            indices.push(i);
            last_match = Some(i);
            q_idx += 1;
        }
    }

    if q_idx == q_chars.len() {
        Some(FuzzyMatch { score, indices })
    } else {
        None
    }
}

/// Score-only convenience.
pub fn fuzzy_score(query: &str, haystack: &str) -> Option<i32> {
    fuzzy_score_any(query, &[haystack])
}

/// A query parsed once: its chars and where each word sits. A caller
/// scoring many candidates builds this one time per keystroke instead of
/// re-splitting the query per candidate (invariant 15).
pub struct FuzzyQuery {
    chars: Vec<char>,
    terms: Vec<std::ops::Range<usize>>,
}

impl FuzzyQuery {
    /// Split `query` into words once.
    pub fn new(query: &str) -> Self {
        let chars: Vec<char> = query.chars().collect();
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
    pub fn score(&self, names: &[&str]) -> Option<i32> {
        if self.terms.len() <= 1 {
            return best_of(&self.chars, names);
        }
        let sum = self
            .terms
            .iter()
            .map(|t| best_of(&self.chars[t.clone()], names))
            .sum::<Option<i32>>()?;
        Some(match best_of(&self.chars, names) {
            Some(whole) => whole + SCORE_WHOLE_QUERY,
            None => sum,
        })
    }
}

fn best_of(needle: &[char], names: &[&str]) -> Option<i32> {
    names
        .iter()
        .filter_map(|h| match_chars(needle, h).map(|m| m.score))
        .max()
}

/// One-shot form of [`FuzzyQuery::score`] for callers with a single item.
pub fn fuzzy_score_any(query: &str, names: &[&str]) -> Option<i32> {
    FuzzyQuery::new(query).score(names)
}

/// Best score across a page's names: its primary display name plus any
/// `alias::` alternatives (issue #302). Aliases score beside the title
/// so `NYC` finds "New York" in every candidate list.
pub fn best_score(query: &str, primary: &str, aliases: &[String]) -> Option<i32> {
    let names: Vec<&str> = std::iter::once(primary)
        .chain(aliases.iter().map(String::as_str))
        .collect();
    fuzzy_score_any(query, &names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_query_matches_everything() {
        assert!(fuzzy_match("", "any").is_some());
        assert!(fuzzy_match("", "").is_some());
    }

    #[test]
    fn miss_returns_none() {
        assert!(fuzzy_match("xyz", "hello").is_none());
        // Order matters.
        assert!(fuzzy_match("ba", "abc").is_none());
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
        assert!(fuzzy_match("Foo", "foobar").is_some());
        assert!(fuzzy_match("foo", "FooBar").is_some());
    }

    #[test]
    fn indices_point_to_matched_chars() {
        let m = fuzzy_match("hl", "hello").unwrap();
        assert_eq!(m.indices, vec![0, 2]);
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
        assert!(best_score("nyc 2024", "Trip 2024", &aliases).is_some());
        assert!(best_score("nyc 2025", "Trip 2024", &aliases).is_none());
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
            assert_eq!(
                fuzzy_score(q, h),
                fuzzy_match(q, h).map(|m| m.score),
                "{q} vs {h}"
            );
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
            assert_eq!(prepared.score(&names), fuzzy_score_any(q, &names), "{q:?}");
            assert_eq!(
                prepared.score(&names[..1]),
                fuzzy_score(q, names[0]),
                "{q:?}"
            );
        }
    }
}
